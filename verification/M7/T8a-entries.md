# Verification report: M7, task 8a: the accountant's file

| | |
|---|---|
| Milestone | M7 Shared services |
| Task | T8a of `docs/design/m7-shared-services.md` ("Task 8 in detail") |
| Cases | EXD-001 to EXD-003, EXD-004's entries file, EXD-010's limit, EXD-011's digest; EXD-013 and EXD-014 (added here) |
| Date | 12 December 2026 |
| Verdict | **Passed.** 8 of 8 end-to-end cases (EXD-001 to 003, EXD-004's entries file, EXD-010's limit, EXD-011's digest, EXD-013, EXD-014); 33 of 33 breaks caught; six earlier break scripts run again, 125 of 125 caught; the workspace from a clean build: 943 passed, 0 failed; `scripts/check`: all passed (955 tests) |

## What was built

- **Two reads, group `journal-read`** (registry `m7.16`); they change nothing:
  - `entry.list --from <day> --to <day> [--account <code>] [--unit <code>] [--document <number>]`: the posted money
    lines that take effect on those days, by the business's own clock, each with its date, document, entry, line,
    account (code and name), the event's reason, amount and currency in minor units, unit and party. Narrowed to an
    account, that account's lines alone.
  - `export.entries --from <day> --to <day> [--account <code>] [--unit <code>]`: the same lines as the accountant's
    file, CSV. Narrowed to an account, each entry with a line on it, whole, so the file still balances.
  - Pending and void entries and quantity entries are left out; a reversal is its own entry. A code that names no
    account, unit or document the caller can see is refused ("there is no account CASHH"). More lines than the
    limit are refused ("narrow the days or the accounts"), never cut.
- **The file** (`ledger-services::exports`): RFC 4180, CR LF, UTF-8 without a byte-order mark, the columns
  `date,document,entry,line,account_code,account_name,description,debit,credit,currency,tax_code,unit,party`. A line
  is a debit or a credit, never both; each amount is written with its currency's places (`1500` yen, `1.250` dinars,
  `120.00` dollars), never as a float. Each entry must balance in each currency or no file is made: a tripwire, as
  the kernel already refuses such an entry.
- **The formula guard, in one place** (`ledger_api::file`): text that a spreadsheet would run (`=`, `+`, `-`, `@`, a
  tab or a carriage return, also behind apostrophes) is written behind one more apostrophe; numbers are never
  guarded. `unguarded` takes exactly one apostrophe off, so every value reads back as written. Task 8b's import uses
  the same functions.
- **The file's answer** (`ledger_api::FileAnswer`): media type, file name, the bytes in base64, their SHA-512 and
  `hash_alg: sha512` (decision 0009). `checked_bytes` refuses bytes that are not their digest, and a digest of
  another algorithm.
- **A currency's places** (`ledger_control::currencies`): the set-up's own currencies first, then ISO 4217's
  exceptions (0, 3 and 4 places), else 2.
- **The seam** (`ledger_services::read_as`): a file read is made in services from the rows the gate gives the
  caller, in the caller's session; every other read goes to the gate as before. `ledgerd` serves reads through it
  over HTTP and MCP.
- **`LEDGER_EXPORT_MAX_ROWS`**: the most lines a file holds, 100000 by default, a whole number from 1 to 1000000;
  anything else stops the service at start with exit 78, naming the setting. In `docs/OPERATING.md`.
- **`tql export entries ... --file <path>`**: the read, then the bytes written to the path once they are their
  digest, created new: never over a file that is there, even one that appeared since. The answer names the file,
  its bytes, rows and digest.

## What it must do

| Case | Test | Result |
|---|---|---|
| EXD-001: the file balances entry by entry and in all; each account's net over every day is its balance | `exd_001_the_entries_export_balances`; units `exd_001_each_line_is_a_debit_or_a_credit`, `exd_001_each_entry_balances_not_only_its_document`, `exd_001_an_entry_that_does_not_balance_makes_no_file` | Passed |
| EXD-002: posted entries only (no hold left or voided, the refused posting made nothing); the reversed taking and its reversal both in; the dated-back one in the day before's file only | `exd_002_only_posted_entries_by_the_day_they_take_effect` | Passed |
| EXD-003: `1500` JPY, `1.250` BHD, `120.00` SGD as written; no float; each currency balances | `exd_003_amounts_by_their_currencys_digits`; units `exd_003_an_amount_is_written_with_its_currencys_places`, `exd_003_the_set_ups_currencies_keep_their_places`, `exd_003_each_currency_balances_with_its_own_places` | Passed |
| EXD-004 (the entries file): `=HYPERLINK("x")` written behind an apostrophe; commas, quotes and a line break quoted; read back, each reason is the one posted | `exd_004_the_entries_file_is_safe_and_reads_back`; units `exd_004_*` in `ledger-api` and `ledger-services` (6) | Passed |
| EXD-010 (the limit): 6 lines with the limit at 4: exit 4, "narrow the days", no file; `0`, `ten`, `1000001`: the service stops, exit 78 | `exd_010_more_lines_than_the_limit_are_refused` | Passed |
| EXD-011 (the digest): the file's SHA-512 is the answer's; a second `--file` to the same path: exit 4, the file unchanged; `--file` without a path: exit 4 | `exd_011_the_file_is_its_digest_and_never_written_over`; units `exd_011_*` in `ledger-api` (2) and `tql` (3) | Passed |
| EXD-013: the list's lines are the file's, in order; `--account CASH` its lines alone; `--unit BUGIS` the shop's taking alone; `--document` the taking and its reversal; the file narrowed to CASH holds each entry touching CASH whole and balances | `exd_013_narrowed_by_account_unit_or_document` | Passed |
| EXD-014: `CASHH`, `NOWHERE`, `J-999999`: exit 4, "there is no account CASHH" and so on, no file | `exd_014_a_code_that_names_nothing_is_refused` | Passed |

EXD-009 (who may export), the rest of EXD-010 (the time limit) and of EXD-011 (MCP, the agent's task) are task 8e.

## Run it again

```
. .dev/local.env && scripts/dev-db up
scripts/capped cargo test -p ledger-api -p ledger-control -p ledger-services --lib
scripts/capped cargo test -p tql --bin tql
scripts/capped cargo build -p ledgerd -p tql
scripts/capped cargo test -p ledgerd --test exports
scripts/capped cargo test -p ledger-gate --test registry_version
CARGO_INCREMENTAL=0 timeout 7200 verification/M7/T8a-entries-mutations.sh
scripts/check
```

## Red and green

| Evidence | What it shows |
|---|---|
| `evidence/T8a-entries.red.log` | The six end-to-end tests, before any code: five fail with "there is no command or read export.entries" after the whole fixture day was posted through `tql`; EXD-010 because the service ignored `LEDGER_EXPORT_MAX_ROWS` (exit 0, not 78) |
| `evidence/T8a-units.red.log` | `FileAnswer`, the guard and `minor_unit`/`written` each `todo!()`: the five unit tests fail, "not yet implemented" |
| `evidence/T8a-units.green.log` | After: `ledger-api` 3, `ledger-control` 27 pass |
| `evidence/T8a-csv.red.log` | The CSV writer and `entries_csv` each `todo!()`: 11 of 11 fail |
| `evidence/T8a-csv.green.log` | After: they pass |
| `evidence/T8a-tql-save.red.log` | `tql`'s `save` a `todo!()`: its three tests fail, "not yet implemented" |
| `evidence/T8a-tql-save.green.log` | After: `tql`'s 16 tests pass |
| `evidence/T8a-entries.green.log` | The six first end-to-end tests pass (before EXD-013 and EXD-014 were written) |
| `evidence/T8a-narrowed.red.log` | EXD-013 and EXD-014 against the code before the fix: EXD-013 fails because the file narrowed to `CASH` is refused, "the entry of event 18 does not balance in SGD (off by 12000 minor units): no file was made"; EXD-014 because `entry.list --account CASHH` answers an empty list (exit 0, not 4); the six others pass |
| `evidence/T8a-narrowed.green.log` | After the fix: the eight end-to-end tests pass |
| `evidence/T8a.green.log` | `cargo clean`, then `cargo test --workspace --no-fail-fast`: 943 passed, 0 failed, 1 ignored (the eval runner's real run, as before) |
| `evidence/T8a-entries-mutations.red.log` | 33 planted bugs, 33 caught (exit 1 = every break caught) |
| `evidence/T8a-rerun-M4-T7-failures-mutations.red.log` | That earlier script, run again on this code: 9 of 9 caught |
| `evidence/T8a-rerun-M5-T1-test-services-mutations.red.log` | That earlier script, run again on this code: 8 of 8 caught |
| `evidence/T8a-rerun-M7-T7a-profile-mutations.red.log` | That earlier script, run again on this code: 33 of 33 caught |
| `evidence/T8a-rerun-M7-T7b-answers-mutations.red.log` | That earlier script, run again on this code: 34 of 34 caught |
| `evidence/T8a-rerun-M7-T9c-mcp-mutations.red.log` | That earlier script, run again on this code: 23 of 23 caught |
| `evidence/T8a-rerun-M7-T10b-link-mutations.red.log` | That earlier script, run again on this code: 18 of 18 caught |

## The tests were tested

`verification/M7/T8a-entries-mutations.sh` plants 33 bugs, one at a time, in the files this task wrote or changed,
and runs the tests named above against each; every one must make at least one test fail. **33 of 33 were caught**
(`evidence/T8a-entries-mutations.red.log`; the script exits 1 when every break is caught, 2 when one is missed).

| Area | Breaks |
|---|---|
| The guard (`ledger_api::file`) | the guard is off; a number is guarded as text is; a value already behind an apostrophe is not guarded again; the import takes off any leading quote |
| The CSV | a line break is not quoted; a quote inside a field is not doubled; a line ends with LF alone; a credit is written as a debit |
| The tripwire | it sums the whole file, not each entry; it is off |
| Places | a currency the tables do not name has none; BHD has two; the fraction loses its leading zeros |
| The answer and `tql` | the digest is not checked; a digest of another algorithm is taken; `tql` writes over a file that is there |
| What is read | pending entries are in; quantity entries are in; the date is UTC's day, not the business's; the last day is left out; the description is the account's name, not the reason |
| The limit | more lines are cut, not refused; it is read one row short; `LEDGER_EXPORT_MAX_ROWS` is not given to the gate; any value is taken |
| Narrowing (EXD-013, 014) | the account narrows nothing; the file narrowed to an account keeps its lines alone; the list narrowed to an account keeps whole entries; the unit narrows nothing; the document narrows nothing; a code that names nothing gives an empty list |
| The seam | it does not make the file; `ledgerd`'s HTTP reads go past it |

**Earlier scripts, run again** because this task changed the files they plant in (`serve.rs`, `currencies.rs`,
`ledger-services`, the gate's reads): M4 task 7 failures 9 of 9, M5 task 1 test services 8 of 8, M7 task 7a profile
33 of 33, task 7b answers 34 of 34, task 9c MCP 23 of 23, task 10b link 18 of 18: 125 of 125 caught. `scripts/check-break-anchors`:
1442 anchors, each found on exactly one line.

## What self-verification found

- **Narrowed to an account, every file was refused.** The design gave the file `entry.list`'s inputs and promised
  that it balances; narrowed to an account's lines, no entry balances, so the tripwire refused every such file, and
  the limit's own advice, "narrow the days or the accounts", led nowhere. None of the first tests narrowed anything.
  Now the file keeps each entry that touches the account, whole; `entry.list` keeps the account's lines, as a page
  of a ledger does. The design says so ("Task 8 in detail"), and EXD-013 tests both.
- **Nothing tested `entry.list` or the three filters:** a broken filter, or an empty list for a mistyped code, would
  have gone unnoticed. EXD-013 and EXD-014 were written after the first code, as found here, and run red against
  it before the fix (`T8a-narrowed.red.log`); six breaks below are theirs. A code that names nothing is now refused
  instead of answered with an empty list or an empty file.
- **The guard missed a value that already began with an apostrophe** (found writing task 8b's breaks, before this
  code): `'=x` was written unguarded and the import took its apostrophe off. The guard now looks past leading
  apostrophes, and a round trip of ten values is tested in both crates.
- **A number must never be guarded:** task 8d's report writes a negative amount as a number; the guard would have
  written `'-120.00`. Numbers are a cell of their own.
- **New code made four earlier breaks ambiguous** (BLD-012): the export limit's refusal repeated the
  statement-timeout's `return ExitCode::from(78);` at the same depth, and the limit was first chained onto the
  statement-timeout's line, both breaks of M4 task 7; JPY and VND were listed twice, once in the set-up's table and
  once in the exceptions, and task 7b's break on VND matched both; rustfmt wrapped one of this task's own lines. The
  new code was reshaped; no earlier script was changed.
- **`cargo clippy -D warnings`** asked for a let-chain in the date check; `tql`'s `Stop` gained `Debug` for its
  tests.

## Not covered

- **Who may export** (EXD-009), the time limit, MCP and the agent's evaluation task: task 8e.
- **Named packages** (Xero, QuickBooks, a Singapore package): no mapping file yet; no claim of compliance until an
  accountant has read a file.
- **The file is held whole in memory** and sent in base64, up to the limit's lines. A streamed file is later work, if
  a business needs more than one file holds.
