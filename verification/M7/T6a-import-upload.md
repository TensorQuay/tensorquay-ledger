# Verification report: M7, task 6a: an import's upload

| | |
|---|---|
| Milestone | M7 Shared services |
| Task | T6a of `docs/design/m7-shared-services.md` ("Task 6 in detail") |
| Cases | IMP-001, IMP-012; IMP-011 as far as the rows (`docs/design/test-cases/phase-1-first-shop.md`, section 5) |
| Date | 6 December 2026 |
| Verdict | **Verified.** A file is read on the person's machine and uploaded as its rows: a messy file and a clean one give the same forty rows, 20,000 rows go in parts with each row kept once, and every value stays the text it was. The service keeps the file's name and SHA-512 and never the file; no event holds a value of it |

## What was built

- **A CSV reader in `tql`** (`crates/tql/src/csv.rs`), with no new dependency. It reads what real files have: a
  byte-order mark, a comma, a semicolon or a tab, quoted values holding the separator, a line break or a quote, blank
  lines, spaces around values, short rows. Every value is text and stays the text it was.
- **`tql import upload <file> --kind parties|items|opening_balances [--key K]`:** the file is read on the person's
  machine and sent as its rows, in parts within the request limit. The service never sees the file.
- **`import.upload`** (command, group `master-data`) and **`import.list`** (read, group `master-data-read`). Registry
  `m7.8`.
- **A new kind of input, a list of texts** (`texts`): a row's values, an empty one among them.
- **Migration 0047:** `control.import_batch`, `control.import_row`, `control.upload_import`.
- **Fixtures** (`crates/tql/tests/fixtures/import/`): `parties-clean.csv`, `parties-messy.csv`, `parties-dups.csv`.
  Forty made-up parties; phones in the fixtures' made-up range, addresses on `example.com`.

## What it must do

| Case | Test | Result |
|---|---|---|
| IMP-001, the reader: the messy file reads into the same forty rows as the clean one, field for field; each row knows the line it began on | `csv::tests::imp_001_a_messy_file_reads_into_the_same_rows_as_a_clean_one` | Passed |
| The reader: the separator is the one the header uses most outside quotes; quotes hold the separator, a line break and a doubled quote; line ends of every kind; blank lines skipped and values trimmed; a short row filled, a long one refused by its line | five tests in `csv::tests` | Passed |
| IMP-011, the reader: formula-like text, a phone number, leading zeros, `1/2`, `TRUE` stay the text they were | `csv::tests::imp_011_every_value_is_text` | Passed |
| The reader says why a file cannot be read: not UTF-8, UTF-16, a quote never closed (by its line), empty, a header alone, a character that is not text. Its limits: 200 columns, 100,000 rows, 10,000 characters a value | `a_file_that_cannot_be_read_says_why`, `a_file_has_its_limits` | Passed |
| IMP-001 through `tql`, against a service of the tests' own: the first part says the kind, the file's own name, the SHA-512 of its bytes, the header row and the count; the messy and the clean file send the same rows; neither the file's folders nor its byte-order mark are sent | `imp_001_import_upload_sends_a_file_s_rows_and_never_the_file` | Passed |
| IMP-012 through `tql`: 20,000 rows go in parts, each within 1 MiB; every row once, in order; the parts after the first name the batch and carry rows only; the keys are `K:1`, `K:2`, ... | `imp_012_a_large_file_goes_in_parts_within_the_request_limit` | Passed |
| `tql` sends nothing of a file it cannot read; a service without `import.upload` is told before anything is sent; a refused part stops the upload and says how far it came; given the command's own inputs it is the command itself; in a file of commands an upload is refused | `import_upload_sends_nothing_of_a_file_it_cannot_read_and_stops_at_a_refused_part` | Passed |
| IMP-001 at the gate, IMP-011 as far as the rows: the batch holds the file's name, its SHA-512 and each row as the texts it was; the event keeps which rows the part carried and no cell and no header; the list shows the batch and no cell; the same file again is the next batch | `imp_001_a_file_is_kept_as_its_rows_and_never_as_the_file` | Passed |
| IMP-012 at the gate: parts in any order; a part sent twice is a replay; a row already held, beyond the file's rows, numbered 0, twice in one part, or of another width is refused and the part keeps nothing; the last row in, the batch is uploaded and takes no further part | `imp_012_a_file_goes_in_parts_and_a_row_is_kept_once` | Passed |
| An upload is checked before anything is kept: twenty-five faults, each named; the limits themselves are taken; a dry run keeps nothing | `an_upload_is_checked_before_anything_is_kept` | Passed |
| Who may: the owner and a manager upload; staff and the accountant do not (exit 5); a further part is its uploader's; the list is for those who read master data | `an_upload_is_its_person_s` | Passed |
| IMP-001 through `tql` and the running service: the two files uploaded are the same forty rows in the database; each batch holds its file's name and SHA-512; no event of an upload holds a cell | `imp_001_a_messy_file_and_a_clean_one_are_the_same_rows` | Passed |
| IMP-012 through `tql` and the running service: 20,000 rows in parts; every row once, under its own number; each part's event says which rows it carried, and they follow one another; the upload sent again with its key is all replays | `imp_012_a_large_file_goes_in_parts` | Passed |
| CLI-010 still holds: every command of the registry, `import.upload` among them, is reached through `tql`'s own flags | `cli_010_every_command_and_read_of_the_registry_is_reached_through_tql` | Passed |
| Every earlier case | `scripts/check` | Passed |

## Run it again

```
. .dev/local.env && scripts/dev-db up
scripts/capped cargo build -p ledgerd -p tql
scripts/capped cargo test -p tql
scripts/capped cargo test -p ledger-gate --test imports
scripts/capped cargo test -p ledgerd --test imports --test tql_service
CARGO_INCREMENTAL=0 timeout 14000 verification/M7/T6a-import-upload-mutations.sh
scripts/check
```

## Red and green

| Evidence | What it shows |
|---|---|
| `evidence/T6a-reader.red.log` | Before the reader: its nine tests fail |
| `evidence/T6a-gate.red.log` | Before the command: "there is no command import.upload" |
| `evidence/T6a-tql.red.log` | Before `tql import upload`: its three tests fail |
| `evidence/T6a-import-upload.green.log` | After: 119 tests of `tql`, the gate, the planner, the schema and the service |
| `evidence/T6a-import-upload-mutations.red.log` | Fifty-one breaks, fifty-one caught (the second run; the first missed one, see below) |
| `evidence/T6a-rerun-*.red.log` | Five earlier break scripts run again: all caught |

**One test file was written with its code:** the uploads through `tql` and the running service
(`crates/ledgerd/tests/imports.rs`). The reader's tests, the gate's and `tql`'s were red first. The breaks show that
each fails when the code is wrong.

## The tests were tested

Fifty-one breaks in `T6a-import-upload-mutations.sh`, each caught:

- **The reader (16):**
  - a byte-order mark becomes part of the first header; a UTF-16 file is not told apart;
  - the separator is always a comma; a separator inside a quoted header is counted;
  - a quote written twice ends the value; a line break inside a value becomes a space; a quote inside a value opens
    a quoted value;
  - values are not trimmed; a blank row is a row; separators after the last header are columns;
  - a long row is cut, not refused; a short row is not filled;
  - a file of any width, of any length; a quote never closed is read to the file's end; a header alone is a file.
- **`tql import upload` (10):**
  - the file's folders are sent with its name; the digest is not of the file's bytes;
  - a part is as large as the file; the parts share one key; a part after the first does not name its batch;
  - an upload goes without the credential; a service without `import.upload` is sent the file;
  - an upload in a file of commands is run; the command's own `--row` is taken for a file's upload; a list of texts
    is sent as one text.
- **The database (11):**
  - a batch is uploaded with its first part; a batch is never uploaded;
  - a row the batch holds is taken again; a row beyond the file's rows, of another width, numbered 0, or twice in
    one part is kept;
  - another person adds to a batch; a part is taken after the batch is uploaded;
  - the first batch is not IMP-000001; a header row with no name is taken.
- **The gate (14):**
  - the event of an upload keeps its cells, keeps its header row, does not say which rows the part carried;
  - a file's folders are taken with its name; a value of any length; a value that is not text; more than 200
    columns; any number of rows;
  - a further part says the kind again; a first part need not say its file; uploading is anyone's;
  - the list shows the oldest batch first; the list counts every batch's rows as each batch's;
  - a list of texts may hold what is not text.

**Five earlier scripts were run again,** because this task changed `tql`, the planner's check of a value and the
gate's check of inputs: M1 `T7-tql` 14 of 14, M4 `T8-tql` 18 of 18, M4 `T9-apply` 25 of 25 (twice: see below), M3 `T3-actors` 12 of 12,
M7 `T1-pack-plan` 16 of 16.

## What self-verification found

- **`tql import upload` took the command's own name away.** Every command must be reachable through `tql`'s flags
  (CLI-010), and `import upload` had become words of `tql` itself. The whole run caught it. Given a file it reads the
  file; given the command's own inputs and no file (`--row`, `--batch`, `--json`) it is the command.
- **A list of texts could not be written as a flag.** It is written with a bar between the texts
  (`--row "n=3,cells=C-3|Lim Tan||A"`). A text that holds a comma or a bar goes by `--json`.
- **A break of M3 lost its place:** the line that sends the credential stood twice in `tql` once the upload sent it
  too. The anchor check refused it (BLD-012); the upload's line is written its own way, and has a break of its own.
- **One break went unnoticed on the first run: "a header row with no name is taken".** My test gave two empty headers
  to rows of three values, and asked only that the answer say "header". With the check gone, the rows' width refused
  it, in words that also say "header". The test now gives three empty headers and asks for "no name". All 51 breaks
  were run again.
- **A check that could have stopped the service's thread.** The breaks showed it: with the "first part" check gone,
  the next line read an input that was not there and panicked. In the code as it is the check comes first, so it
  cannot happen; the inputs are read so that it cannot happen after a later change either.
- **A break of M4 left files behind.** "The words of a step are not quoted" lets a shell read `amount > 500.00` as a
  redirect, and leaves empty files named `300.00` and `500.00` where the tests ran. `git add -A` staged them. They are
  removed, and that script now removes them after each break; it was run once more (25 of 25).
- **Two rows of the messy fixture were meant to be short and were not** (their last value was not empty). The
  generator now drops the empty values at the end of rows 12 and 40.

## Not covered

- **XLSX.** The design named it "with a dependency". Every spreadsheet program saves CSV; a parser of a compressed
  binary format waits until a pilot asks.
- **Text that is not UTF-8** (an old Windows code page). The reader refuses it and says to save as "CSV UTF-8". It
  does not guess a code page: a wrong guess corrupts names without a sign.
- **A batch left half uploaded.** It stays `uploading`, and shows so in `tql import list`. `import.cancel` is part
  6d.
- **A rule that holds `import.upload` for approval.** The held command keeps its inputs until it is decided, as every
  held command does: for an upload that is the part's rows.
- **Reading the rows back.** Nothing in this part returns a cell. The mapping's sample rows are part 6b, with their
  permission.
- **The mapping, the preview and apply:** parts 6b, 6c and 6d.
