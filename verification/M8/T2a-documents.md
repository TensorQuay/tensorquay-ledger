# Verification report: M8, task 2a: documents in the kernel

| | |
|---|---|
| Milestone | M8 Shop track: version 1 |
| Task | T2a of `docs/design/m8-shop-track.md`: the kernel's documents of trade (decision 0015's six changes), for the `record_*` functions of tasks 4 and 5 |
| Design | Section 14 ("Task 2a in detail"); section 4.4, step 2 (counters in type order); section 7.4 (GST rounding) |
| Date | 16 December 2026 |
| Verdict | **Passed at level 1.** 13 tests, written before the code, failed (13 of 13) and now pass; the whole check passes; 16 of 16 breaks caught |

## What was built

Migration `0055_documents.sql`:

- **`kernel.document`** gains `currency`, `total_minor`, `tax_minor`, `source` and `outside_ref`. Total and tax come
  together, with a currency; source and reference come together. A unique index on (business, source, reference) is
  the guard of an outside reference.
- **`kernel.document_line`** gains `tax_code`, `tax_rate`, `tax_minor`, `discount_minor` and `order_discount_minor`
  (the last two 0 by default).
- **`kernel.link_kind`** (business, kind, from type, to type): the links a business allows. The installer's link-kinds
  section fills it (task 3). **`kernel.document_link`** (from, to, kind, event, at): unchangeable, like the rest of the
  history; seen by the service with the document it starts from, as lines are.
- **`kernel.next_number(doc_type)`** takes every number: it locks the type's counter and notes the type in the event. A
  type that sorts (bytewise) before one the event has already numbered is invalid input naming both, so every event
  takes its counters in one order. `kernel.create_document` (journals) now takes its number through it.
- **`kernel.make_document(doc)`** makes a document with its totals and, from an outside system, its source and
  reference. A reference taken before under the same source is refused (`document.outside-ref-taken`, naming the first
  document): the unique index's violation is turned into that refusal, so two at once can't both pass.
- **`kernel.write_document_lines(document, lines)`** writes a document's lines once, in its own event
  (`document.lines-in-own-event`). With a total, their totals and their tax must add up to the document's
  (`document.lines-add-up`, naming both sums). A deferred constraint trigger stops a document with a total and no lines
  from committing.
- **`kernel.link_documents(from, to, kind)`**: from a document of this event (`document.link-in-own-event`), of a kind
  the business allows for the two types (`document.link-kind`), never to itself.
- **`kernel.write_entry`** takes a `document_id` from the kernel: the entry goes under that document, with no journal
  document and no `J-` number, and only if the document was made by the current event (`entry.own-document`).
  **`kernel.post_entry`** strips `document_id`, as it strips `reverses_entry_id`.
- **None of these is granted to `ledger_app`.** Functions are not executable by the service unless granted (0001's
  default privileges); the `record_*` functions of tasks 4 and 5 will be.

## What it must do (section 14.3)

| Case | Test (`crates/ledger-kernel/tests/documents.rs`) | Result |
|---|---|---|
| An entry pointed at a document of this event: recorded under it; no `J-` number taken; its line kept with its tax | `an_entry_goes_under_a_document_of_its_own_event` | Passed |
| SAL-005: an entry pointed at a document of an earlier event: refused, `entry.own-document`, naming its number | `sal_005_an_entry_pointed_at_an_earlier_events_document_is_refused` | Passed |
| `post_entry` given a `document_id`: stripped, a journal document as before | `post_entry_strips_a_document_id` | Passed |
| A refund number then a sale number: in order. A sale then a refund, or a sale then a journal: invalid, naming both types | `a_sale_number_then_a_refund_number_is_refused` | Passed |
| SAL-008: two exchanges and a sale at once, 200 rounds, three connections: no deadlock; `R-000001` to `R-000400` and `S-000001` to `S-000600`, no gap, none twice | `sal_008_numbers_have_no_gap_and_no_twin_under_load` | Passed |
| A second document with the same source and reference: refused, naming the first; another source takes it; a source without a reference is invalid | `an_outside_reference_is_taken_once_per_source` | Passed |
| The same reference twice at once: the second waits on the index, then is refused, naming the first | `an_outside_reference_taken_twice_at_once_is_refused` | Passed |
| Lines whose totals, or whose tax, don't add up: refused, naming both sums | `lines_that_do_not_add_up_are_refused` | Passed |
| Lines for a document of an earlier event: refused; a second call: invalid | `lines_belong_to_their_documents_own_event_and_come_once` | Passed |
| A document with totals and no lines, committed: the commit fails (invalid), no event, no number | `a_document_with_totals_and_no_lines_does_not_commit` | Passed |
| A link of an unknown kind, or of a kind that doesn't allow the types: `document.link-kind`; from an old document: `document.link-in-own-event`; to itself: invalid; a right one is made | `links_follow_their_kinds_and_start_in_their_own_event` | Passed |
| A link changed or deleted: refused (`history.unchangeable`) | `a_link_is_unchangeable` | Passed |
| The service calling `make_document`, `next_number`, `write_document_lines` or `link_documents`: permission denied | `the_service_cannot_make_bare_documents` | Passed |
| Every earlier kernel case unchanged (journals, holds, reversals keep their documents) | the whole check | Passed |

**Written before the code.** The 13 tests were run before migration 0055 existed: 13 of 13 failed (the setup's
`kernel.link_kind` did not exist). With the migration, three failed on the tests' own mistakes, fixed before the
check:

- the links test went on in a transaction a refusal had ended: each refusal now has its own transaction;
- the strip test made a sale and then posted a journal in one event, which the type order rightly refuses (`journal`
  sorts before `sale`): it now points `post_entry` at a sale of an earlier event, which `write_entry` itself would
  refuse, so only stripping lets it through;
- a tax rate of 9 reads back as `9.0000` (`numeric(9, 4)`).

## Found on the way

- **A journal can't follow a sale's number in one event.** That is the type order working: a `record_*` function puts
  its entries under its own document, so it never needs a journal number. If a later function does need both, it takes
  the journal's first (`journal` sorts before `refund` and `sale`).
- `nullif` is SQL syntax, not a function: it can't be written `pg_catalog.nullif`.
- **27 earlier breaks pointed at functions 0055 replaces** (`write_entry`, `post_entry`, `create_document`), in ten
  scripts of M1, M2, M3 and M6. The anchor check (BLD-013) named every one. Each is re-pointed to the definition in
  force in 0055, and each script restores 0055. Three needed a new anchor: M2 T6's on `post_entry`'s new line, and two
  lines 0055 held twice. `write_entry` now checks a new document's dims once, before its branches, instead of in each
  (as before: a journal's and now a document of trade's, never a reversal's or a hold's post). `make_document`'s
  closed-unit line is worded apart from `create_document`'s. The ten scripts were run again with their breaks
  re-pointed, on 17-18 December (below, "The re-pointed scripts, run again").
- The ledger counted its tables and migrations in two tests (`schema.rs`, `ledgerd/tests/migrate.rs`): 55 migrations,
  36 tables with `link_kind` and `document_link`.
- **Not tested at this level:** `make_document`'s refusal of a closed unit (the same code as `create_document`'s, which
  M3's tests cover). Its own test comes with task 4's `record_*` functions: a closed shop takes no sale.

## Breaks

`verification/M8/T2a-documents-mutations.sh`, run 16 December 2026 15:56 with the development database up: **16 of 16 caught**.

| Break | Caught by |
|---|---|
| write_entry takes a document of any event | `sal_005_an_entry_pointed_at_an_earlier_events_document_is_refused` |
| post_entry does not strip document_id | `post_entry_strips_a_document_id` |
| the type-order check dropped | `a_sale_number_then_a_refund_number_is_refused` |
| the counter's lock dropped | `ker_011_two_kernel_callers_at_once_take_the_next_number_not_the_same_one`, `sal_008_numbers_have_no_gap_and_no_twin_under_load` |
| the outside reference's index not unique | `an_outside_reference_is_taken_once_per_source`, `an_outside_reference_taken_twice_at_once_is_refused` |
| the lines' sums unchecked | `lines_that_do_not_add_up_are_refused` |
| the lines' tax unchecked | `lines_that_do_not_add_up_are_refused` |
| lines written for a document of any event | `lines_belong_to_their_documents_own_event_and_come_once` |
| lines written twice | `lines_belong_to_their_documents_own_event_and_come_once` |
| a document with totals and no lines commits | `a_document_with_totals_and_no_lines_does_not_commit` |
| the link kind unchecked | `links_follow_their_kinds_and_start_in_their_own_event` |
| a link from a document of any event | `links_follow_their_kinds_and_start_in_their_own_event` |
| a document linked to itself | `links_follow_their_kinds_and_start_in_their_own_event` |
| a link changed | `a_link_is_unchangeable` |
| make_document granted to ledger_app | `the_service_cannot_make_bare_documents` |
| source without outside reference accepted | `an_outside_reference_is_taken_once_per_source` |

## The re-pointed scripts, run again

Each script from its own folder, with the development database up and every binary the tests drive built first
(`cargo build --workspace --bins`), one at a time through the build lock. Each ends by checking that the tests pass
again on the code as it is.

| Script | Breaks caught | Log |
|---|---|---|
| `verification/M1/T4-functions-mutations.sh` | 12 of 12 | `evidence/T2a-rerun-M1-T4-functions.log` |
| `verification/M2/T3-owes-mutations.sh` | 7 of 7 | `evidence/T2a-rerun-M2-T3-owes.log` |
| `verification/M2/T4-holds-mutations.sh` | 18 of 18 | `evidence/T2a-rerun-M2-T4-holds.log` |
| `verification/M2/T5-documents-mutations.sh` | 9 of 9 | `evidence/T2a-rerun-M2-T5-documents.log` |
| `verification/M2/T6-history-mutations.sh` | 11 of 11 | `evidence/T2a-rerun-M2-T6-history.log` |
| `verification/M2/T8-redact-merge-mutations.sh` | 9 of 9 | `evidence/T2a-rerun-M2-T8-redact-merge.log` |
| `verification/M2/T9-property-mutations.sh` | 8 of 8 | `evidence/T2a-rerun-M2-T9-property.log` |
| `verification/M3/T1-tree-mutations.sh` | 14 of 14 | `evidence/T2a-rerun-M3-T1-tree.log` |
| `verification/M3/T2-dimensions-mutations.sh` | 12 of 12 | `evidence/T2a-rerun-M3-T2-dimensions.log` |
| `verification/M6/T8a-hot-path-mutations.sh` | 10 of 10 | `evidence/T2a-rerun-M6-T8a-hot-path.log` |

**All 10 scripts: 110 of 110 breaks caught**, and each ended "restored: the tests pass again on the code as it is"
(17 December 17:04 to 18 December 00:31).

**A first attempt didn't count, and was thrown away.** On 17 December, M2's T3 and T4 scripts ended "not restored":
132 tests failed on the code as it is. Every failure said `target/debug/tql is not built`: `cargo test -p ledger-gate
-p ledgerd` builds no `tql`, and this worktree had never built one. With nothing able to pass, each "caught" proved
nothing, so those logs were deleted and the run started again with every binary built first.

## Run logs

- `cargo test -p ledger-kernel --test documents` before migration 0055: 13 failed of 13.
- The same with 0055: 13 passed (after the three test fixes above); with `--test functions`: 14 passed.
- `scripts/check`, 16 December 2026 15:57 to 16:03: **all passed**: format, lint, fault points, 1084 tests in 154
  suites, crate graph, licences, guardrails, 68 tool tests, 1631 break anchors each found on exactly one line, secrets,
  evidence.
- `verification/M8/T2a-documents-mutations.sh`, 15:56: caught 16, missed 0 (table above).
