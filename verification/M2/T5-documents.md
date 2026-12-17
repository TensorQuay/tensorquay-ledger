# Verification report: M2, task 5: documents

| | |
|---|---|
| Milestone | M2 Kernel |
| Task | T5 of `docs/design/m2-kernel.md` |
| Date | 29 November 2026 |
| Verdict | **Verified**, with the limits listed under "Not covered" |

## What was built

- **`migrations/0008_documents.sql`:**
  - `numbering`: one counter per type of document, `J-` for journals. It is read under its row lock and moved in the
    command's own transaction, so a command that is refused or only previewed rolls it back: numbers have no gap and
    no repeat, whatever happens around them (KER-011).
  - `document`, `document_status` (the history of a document's statuses), and `document_line` for the documents of
    trade that come with M8 (a journal's lines are its entry's lines).
  - `workflow_move`: the moves a status may make, as data. Those that ship with the core (a hold posted or voided, a
    journal reversed) are made by the kernel alone; a move a business adds is one a person may make with
    `document.move`. So nobody can mark a journal reversed without the reversing entry (task 6).
  - Numbering and the core's moves ship with every business, by a trigger.
  - `kernel.create_document` and `kernel.move_document` are the kernel's; `kernel.set_document_status` is the service
    role's door for `document.move`.
  - Every `journal.post` is now a journal document: `write_entry` makes it (pending for a hold, posted otherwise), and
    the post or void of a hold belongs to the hold's document and moves its status.
- **The gate:** the reply of `journal.post` names its document; `document.move`; the read `document.get`.

## What it must do

| Case | Test (in `crates/ledger-gate/tests/documents.rs`) | Result |
|---|---|---|
| A journal is a document | `every_journal_is_a_numbered_document` (J-000001, J-000002; type, status, history; an unknown number not found) | Passed |
| KER-011 (numbers) | `ker_011_numbers_have_no_gap_whatever_is_refused_or_previewed`: a preview takes no number; twenty callers at once for ten shoes, ten sold and ten refused by the rule; the numbers are exactly J-000001 to J-000011 | Passed |
| KER-012 | `ker_012_only_a_move_the_workflow_lists` (a move not listed refused, `document.move-listed`, with from and to; the kernel's move to "reversed" refused by hand; a business lists posted to checked and it is allowed; the history; an unknown document named) | Passed |
| A hold's document | `a_hold_is_a_pending_document_until_it_is_resolved` (pending, then posted or voided; the resolution under the same document, taking no number) | Passed |
| KER-025 | `ker_025_a_document_does_not_change_behind_the_kernel` (the service role cannot change a document, its number, its history, the workflow or the counter) | Passed |

## Run it again

```
. .dev/local.env && scripts/dev-db up
scripts/capped cargo test -p ledger-gate --test documents
verification/M2/T5-documents-mutations.sh
scripts/check
```

## Red and green

| Evidence | What it shows |
|---|---|
| `evidence/T5-documents.red.log` (29 Nov, 08:36 UTC) | The five tests before the code: all fail; a journal's reply names no document |
| `evidence/T5-documents.green.log` (29 Nov, 09:21 UTC) | Five pass |
| `evidence/T5-check.green.log` | The whole check: 229 Rust tests, the crate graph (6 crates, 6 edges, all allowed), 43 guardrail tests, 33 tool tests, the secret scan, the evidence audit |

## The tests were tested

| Evidence | What it shows |
|---|---|
| `evidence/T5-documents-mutation.red.log` (29 Nov, 09:24 UTC) | Nine breaks, nine caught: the counter not moving; the counter read without its lock (caught by the twenty callers); any move allowed; a person making the kernel's moves; the history keeping the old status; a hold's post opening its own document; a posted or voided hold's document staying pending; the reply naming no document |

## What self-verification found

- **One gap.** The first run of the breaks caught 8 of 9: no test tried a kernel's move by hand. A case was added first
  (`document.move` to "reversed" is refused). Second run: 9 of 9.
- **A helper that did not need to exist.** The first draft of the test of twenty callers drove the futures with a
  hand-made `join_all`; it was replaced before the red run by `tokio::task::JoinSet`, which is simpler and plainly
  right.
- The tests that count migrations (eight), tables (twenty), commands (thirteen) and the kernel's doors (nine) were
  updated with the change.

## Not covered

- Who may make which move: the workflow's `permission` (section 4.2 of the foundation design) comes with access (M3).
- Documents of trade, their lines, totals and parties: M8.
- A journal reversed: task 6, which uses the kernel's move "posted to reversed".

## Screenshots

| Image | What it shows |
|---|---|
| `evidence/T5-documents.red.png`, `evidence/T5-documents.green.png` | The tests failing, then passing |
| `evidence/T5-documents-mutation.red.png` | The nine breaks, each caught by name |
| `evidence/T5-check.green.png` | The whole check, all passed |
