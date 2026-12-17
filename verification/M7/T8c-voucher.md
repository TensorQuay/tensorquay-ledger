# Verification report: M7, task 8c: the licence check, the fonts, the journal voucher

| | |
|---|---|
| Milestone | M7 Shared services |
| Task | T8c of `docs/design/m7-shared-services.md` ("Task 8 in detail"; "Task 8c: what reading the code settled") |
| Cases | EXD-006, EXD-007, EXD-012, BLD-017 |
| Date | 12 December 2026 |
| Verdict | **Passed.** 4 of 4 cases (EXD-006, EXD-007 and EXD-012 end to end through the real service and `tql`, and through a real install; BLD-017 through `scripts/check`); 31 of 31 breaks caught; five earlier break scripts run again, 120 of 120 caught; the workspace from a clean build: 984 passed, 0 failed, 1 ignored; `scripts/check`: all passed (996 tests) |

## What was built

- **`scripts/check-licences` (BLD-017), run by `scripts/check`:** reads every package the build may use from
  `cargo metadata --locked` and judges its SPDX licence expression: `OR` passes when either side is accepted, `AND`
  only when both are, `WITH` by its licence, `/` as `OR`. Accepted: MIT, Apache-2.0, BSD-2-Clause, BSD-3-Clause, ISC,
  Zlib, Unicode-3.0, OFL-1.1. One package is accepted by name: `webpki-root-certs`, whose data licence is
  CDLA-Permissive-2.0; the exception covers that package alone. A package that names no licence (only a licence file)
  is named for a person to read. Every refused package is named, not only the first; a graph that cannot be read
  fails and says so. Today: 309 packages, each accepted.
- **The PDF layer (`ledger-services`, `exports/pdf.rs`), on krilla 0.8.1 and skrifa 0.42.1:** A4 pages, each line
  cut into runs by the first font of the fonts folder that has each character (krilla draws one font per call and
  falls back to nothing), drawn run by run and advanced by the fonts' own widths. A character no font has is refused,
  naming its script and the fonts folder ("this document needs a font for Chinese (订, U+8BA2); add one to the fonts
  folder"). The same lines give the same bytes: the PDF's ID is the first 16 bytes of the SHA-512 of the business's
  name and the document, and it carries no date. A font collection (`.ttc`) gives its Simplified Chinese face (a
  family name with the word `SC`), else its first.
- **`document.get` gains three things** (registry `m7.18`): each line's `account_name`; `reasons`, the reason of each
  event that wrote the document's entries, in order; and `day`, the posting's day in the business's time zone (as the
  entries file has it), as the voucher prints the business's day, not the database's.
- **The journal voucher (`exports/voucher.rs`):** the business's name, "Journal voucher" and the number; the day, the
  status and the unit; each reason, wrapped between words; a table of Line, Account, Name, Party or SKU, Debit,
  Credit, Currency, a positive amount under Debit and a negative one under Credit, in the currency's decimals with
  thousands apart; the totals per currency, kept together; a footer "J-000006 · page 1 of 2". A posted hold shows
  its posted lines, a pending one its hold's lines, and the status says which. A name too long for its column is cut
  with "..."; a key (an account code, a party code, a SKU, a line number) is never cut, but set smaller to fit, as
  amounts are. A long journal runs onto further pages, each with the table's head and "continued".
- **`document.render --number J-…`, group `journal-read`:** the gate reads the document as `document.get` does and
  `ledger-services` draws it with the fonts of the fonts folder (`LEDGER_FONTS_DIR`, default `/fonts`), read at each
  render. The answer is a file, `application/pdf`, `J-000001.pdf`. No such document: "there is no such document as
  J-999999 in this business". No fonts folder: a refusal naming it; every other read goes on.
- **`tql document render <number> --file <path>`**, saved as the other files are.
- **The install's fonts folder:** `scripts/install --fonts FOLDER`; `fonts/` (0700, its files 0600) beside the
  install's other folders, mounted read-only at `/fonts`, filled once while it holds no font: from `--fonts` (the fonts
  and their OFL, licence and notice files), else the machine's Noto Sans and Noto Sans CJK with the OFL. It never
  replaces a font the owner put there.
- **Test fonts** (`crates/ledger-services/tests/fixtures/fonts/`), cut once by `scripts/make-test-fonts` (fontTools
  4.55.3, pinned, in a throwaway environment) from Noto Sans and Noto Sans CJK: a Latin face (14 KB), a CJK face
  holding the characters the tests use (4.4 KB), a two-face collection, Japanese first as Noto's is (8.9 KB); renamed
  "Ledger Test …" as the OFL asks of a modified font, with the OFL, a notice of each source's copyright, and their
  digests. A second run gives the same bytes.
- **`docs/OPERATING.md`:** `LEDGER_FONTS_DIR` under Settings; a section "Documents as PDF".

## What it must do

| Case | Test | Result |
|---|---|---|
| EXD-006: a posting renders through `tql`; the text read back holds the business's name, the number, the day, the status, each line's account, name and amount, and the totals, equal to `document.get`'s; a second render is byte for byte the first | `exd_006_a_journal_renders_as_its_voucher` (through the service and `tql`); install check "a journal renders as its voucher through the install"; units `exd_006_the_voucher_reads_back_as_the_document_says`, `exd_006_the_same_document_gives_the_same_bytes_and_another_other_bytes`, `exd_006_the_totals_are_the_lines_sum_for_each_currency`, `exd_006_the_same_lines_give_the_same_bytes`; gate `exd_006_a_document_names_its_accounts_and_gives_its_reasons` | Passed |
| EXD-007: a posting, a refused posting, a posting: J-n and J-n+1, both render | `exd_007_numbers_without_a_gap_each_with_its_voucher` | Passed |
| EXD-012: an account named 订金, the reason "陈大文的订金"; it reads back; without the CJK font, a refusal naming the script and the fonts folder, and no file | `exd_012_other_scripts_and_a_party_by_its_code_only`; units `exd_012_chinese_reads_back_and_without_its_font_is_refused`, `exd_012_the_reader_reads_latin_and_chinese_on_one_line`, `exd_012_a_character_no_font_has_is_refused_naming_its_script` | Passed |
| BLD-017: every package the build may use carries an accepted licence; AND, OR, the one exception, a licence file only, every refusal named, a graph that cannot be read | 11 checks in `scripts/tests/tools_test.sh`; `scripts/check` | Passed |
| The voucher's own promises: debit and credit columns, every reason in order, a reason wrapped between words, decimals and thousands, a party by its code, a posted hold vs a pending one, pages with the head and the footer, a name cut, a key never cut | the other 10 units of `exports::voucher` | Passed |
| The PDF's own promises: runs by the first font that has each character, widths, a file that is not a font, a collection's face, the reader keeps columns apart and pages in order | the other 5 units of `exports::pdf` | Passed |
| No fonts folder: a refusal naming it; `document get` still answers. No such document: exit 4, no file | `without_a_fonts_folder_a_render_says_what_to_do_and_other_reads_go_on`, `no_such_document_no_file` | Passed |
| The install: the fonts folder holds the fonts given and the OFL; mounted at `/fonts`, read-only; a journal renders; run again, a font the owner added is kept and nothing is copied again | 4 checks in `scripts/tests/install_test.sh` | Passed |

## Run it again

```
. .dev/local.env && scripts/dev-db up
scripts/tests/tools_test.sh
scripts/capped cargo test -p ledger-services --lib exports::
scripts/capped cargo test -p ledger-gate --test documents --test handlers --test registry_version
scripts/capped cargo build -p ledgerd -p tql
scripts/capped cargo test -p ledgerd --test vouchers
scripts/tests/install_test.sh
CARGO_INCREMENTAL=0 timeout 7200 verification/M7/T8c-voucher-mutations.sh
scripts/check
```

## Red and green

| Evidence | What it shows |
|---|---|
| `evidence/T8c-licences.red.log` | The 11 licence checks before `scripts/check-licences` existed: each fails, "No such file or directory" (53 passed, 11 failed) |
| `evidence/T8c-licences.green.log` | After: the tool tests 64 of 64 |
| `evidence/T8c-fonts.red.log` | The three test-font checks before the fonts were cut: no fonts, no OFL, not renamed (3 failed) |
| `evidence/T8c-fonts.green.log` | After: 67 of 67 |
| `evidence/T8c-pdf.red.log` | The PDF layer a `todo!()`: its 6 tests fail, "not yet implemented: Fonts::new" |
| `evidence/T8c-pdf.green.log` | After: 7 of 7 (the reader's own test added with it) |
| `evidence/T8c-document.red.log` | `document.get` before the change: no `account_name` on a line |
| `evidence/T8c-document.green.log` | After: the documents tests 7 of 7, the handlers' contract and the registry's pin |
| `evidence/T8c-document-day.red.log` | `day` before the change: missing |
| `evidence/T8c-document-day.green.log` | After: passes, with the contract and the pin |
| `evidence/T8c-voucher.red.log` | The voucher a `todo!()`: its 10 tests fail, "not yet implemented: voucher::voucher" |
| `evidence/T8c-voucher.green.log` | After: the exports' 34 tests pass |
| `evidence/T8c-render.red.log` | The 5 end-to-end tests before `document.render`: each fails |
| `evidence/T8c-render.green.log` | After: 5 of 5, with the MCP and agent-skill tests that list the reads |
| `evidence/T8c-collection.red.log` | A collection's face, `todo!()`: "not yet implemented: Fonts::with_preference" (7 passed, 1 failed) |
| `evidence/T8c-collection.green.log` | After: 8 of 8 |
| `evidence/T8c-install-fonts.red.log` | The install's tests before `--fonts`: the install refuses the unknown option, 71 checks fail |
| `evidence/T8c-install-fonts.green.log` | After: 85 of 85 |
| `evidence/T8c.green.log` | `cargo clean`, then `cargo test --workspace --no-fail-fast`: 984 passed, 0 failed, 1 ignored (the eval runner's real run, as before) |
| `evidence/T8c-voucher-mutations.red.log` | 31 planted bugs, 31 caught (exit 1 = every break caught) |
| `evidence/T8c-rerun-T8b-records-mutations.red.log` | That earlier script, run again on this code: 24 of 24 caught |
| `evidence/T8c-rerun-T8a-entries-mutations.red.log` | That earlier script, run again on this code: 33 of 33 caught |
| `evidence/T8c-rerun-T5-documents-mutations.red.log` | M2's documents script, run again on this code: 9 of 9 caught |
| `evidence/T8c-rerun-T10b-link-mutations.red.log` | That earlier script, run again on this code (two anchors re-pointed): 18 of 18 caught |
| `evidence/T8c-rerun-T7c-install-mutations.red.log` | That earlier script, run again on this code: 36 of 36 caught |

**Four tests came after their green**, found while planning the breaks: `a_debit_under_debit_and_a_credit_under_credit`,
`every_reason_in_its_order`, `a_long_reason_wraps_between_words` and, in the gate's `exd_006`, a posting dated 07:00
in Singapore yesterday. They pass on the code; that each one bites is shown by its break (below), which no other
test caught. They run in `evidence/T8c.green.log` and the check.

## The tests were tested

`verification/M7/T8c-voucher-mutations.sh` plants 31 bugs, one at a time, in the files this task wrote or changed,
and runs the tests named above against each; every one must make at least one test fail. **31 of 31 were caught**
(`evidence/T8c-voucher-mutations.red.log`).

| Area | Breaks |
|---|---|
| The licence check (`scripts/check-licences`) | AND passes when one side is not accepted; OR is taken as AND; the exception covers every package of its licence; a package with only a licence file passes; a graph that cannot be read passes; only the first refusal is named |
| The PDF (`exports/pdf.rs`) | the ID from the clock; the fonts tried out of the folder's order; a run drawn by a font lacking one of its characters; a character no font has drawn, not refused; a width that ignores the size; the page upside down; a collection's face chosen by a part of a word |
| The voucher (`exports/voucher.rs`) | the number from another field; the totals not the sum; a debit under Credit; a party left off; a key cut like a name; a posted hold showing its hold's lines; a continued page without the head; the pages numbered wrong; the day as the database writes it; only the first reason; a long reason cut inside a word |
| `document.get` (`ledger-gate`) | an account named by its code; the reasons in the wrong order; the day in UTC |
| The seam and `tql` | `document.render` sent to the gate; `tql` takes no number word |
| The install | the fonts folder not given to the service; the fonts copied again over what is there |

**Earlier scripts, run again** because they test code this task changed (the records and entries files beside the
voucher in `exports/`, `document.get`, the install): M7 task 8b records 24 of 24, task 8a entries 33 of 33, M2 task 5 documents 9 of 9, M7 task 10b link 18 of 18, task 7c install 36 of 36: 120 of 120 caught. Two of task 10b's anchors sat on install lines
this task changed (the page key's mount, the service's signature); they are re-pointed at the new lines and still
take out what they took out. `scripts/check-break-anchors`: 1497 anchors, each found on exactly one line.

## What self-verification found

- **Ubuntu's CJK font would have printed Chinese in Japanese forms.** The machine's Noto Sans CJK is one collection of
  ten faces, and its first is Japanese; krilla and skrifa take a collection's first face. A Singapore business's
  订金 would have been drawn with Japanese glyph forms. The Ledger now takes the face whose family holds `SC`, else
  the first, and reads only that face. The test collection holds a Japanese face first, as Noto's does, so the test
  bites.
- **A voucher prints the business's day; `document.get` gave the database's.** `effective_at` is written in UTC, so a
  posting before 08:00 in Singapore would print the day before. `document.get` gains `day` (three additions, not the
  design's two). The first gate test only failed between midnight and 08:00 Singapore time; it now posts at 07:00
  yesterday, which fails at any hour if the zone is lost.
- **lopdf reads each text object as its own line**, and krilla writes one per run, so "Deposit 订金 120.00" read back
  as three lines. A test-only reader (`exports/read_back.rs`) follows the text matrices, decodes each font, reads each
  glyph's width from the font's `/W`, and gives rows top first with their pieces spaced as drawn. It has its own test,
  and the end-to-end tests use the same file.
- **The first layout cut its own headings** ("Total" became "To...", "Currency" was cut) and the reader's
  one-em-per-character guess ate real gaps. A cell now runs on over empty cells to its right; columns moved; the
  reader reads real widths.
- **A key cut is a wrong key.** "BND-CUSTOMERS" printed as "BND-CUSTOM...". Keys are now set smaller, never cut; only
  names are cut.
- **Four promises had no test** (debit or credit column, every reason, wrapping between words, the business's day at
  any hour); found while planning the breaks, tested, and each break caught by its new test alone.
- **The M3 contract test refuses a read registered mid-list:** `document.render` is registered last.
- **The end-to-end "no such document" test first passed for the wrong reason** (`tql` exits 4 for an unknown read too);
  it now asserts the words. 订金, a deposit, needs `--allow-negative true` (a deposit held stands below zero).
- **The install test's first green failed on the test itself:** `journal post --json` wants a value (only
  `status --json` is special); it uses `--output json`, and its failure now shows `tql`'s words.
- **The licence check flagged one package of the tree:** `webpki-root-certs` (CDLA-Permissive-2.0, a data licence);
  accepted by name, and only for that package. krilla, skrifa and lopdf added 63 packages, all accepted.
- **The same lines give the same bytes across separate processes**, not only within one (three runs, one digest).

## Not covered

- **The install's default fonts** (no `--fonts`: the machine's Noto) are not run by the install's test; running them
  would double its time. Covered by reading.
- **A long key prints small:** a 35-character code fits at about 4.5 pt; legible on screen, small on paper. Wrapping
  keys may come with M8's real documents.
- **The fonts are read at each render** (a CJK font is about 20 MB); a cache can come later.
- **No setting chooses a collection's face** other than `SC` (a Japanese or Korean business): a follow-up
  (`LEDGER_FONTS_PREFER`).
- **A report as one page (EXD-008), who may export (EXD-009), the agent's task and MCP** are tasks 8d and 8e.
