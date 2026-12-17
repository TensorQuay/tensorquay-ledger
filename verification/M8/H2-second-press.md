# Verification report: M8, H2: a second Approve on the approval page says approved, not rejected

| | |
|---|---|
| Milestone | M8 |
| Task | H2: the approval page answered "rejected" to a second press of Approve |
| Cases | APR-011 (`docs/design/test-cases/phase-1-first-shop.md`, section 8) |
| Date | 17 December 2026 |
| Verdict | Passed. Red: the APR-011 test fails on the fault (a second Approve answers "Rejected"); green 20 of 20; 5 breaks of 5 caught; the whole `scripts/check` passed (1083 cargo tests, 68 tool tests) |

## The fault

When the same session sends the same decision again, `Gate::decide_on_page` answers it from the request as it stands
(`PageDecision::Already`), because the gate's own replay cannot (an approval is recorded under the held command's
event). It told an approval from a rejection by comparing the request's status with `approved`. The table never holds
that status: an approved request is stored as `committed` (the statuses are pending, committed, refused, rejected,
expired). So a second press of Approve, on a request the first press approved, answered 200 with
"APR-… is rejected: nothing of it is recorded." Nothing was recorded twice, and the request stayed approved; only the
words were wrong. The APR-011 test checked the status code and the number of events, not the words.

## What was changed

- `crates/ledger-gate/src/lib.rs`, inside `decide_on_page` only: the status compared is `committed`, with a comment
  naming the statuses.
- `crates/ledgerd/tests/approval_page.rs`: APR-011's second press now checks the words ("is approved, and its command
  is recorded.", never "rejected") and the page's headers; a new test, `a_second_reject_press_says_rejected_again`,
  checks the other side.
- `docs/design/test-cases/phase-1-first-shop.md`: APR-011 asks for the same words, and covers a rejection.

## What it must do

| Promise | Test | Result |
|---|---|---|
| APR-009 and APR-011: an approval from the page is the gate's own, one event; the same form again says approved, in the same words, still one event | `approval_page::an_approval_from_the_page_is_the_gates_own` | Passed |
| APR-011, a rejection: the same form again says rejected, in the same words; the rejection's own event once, nothing of the held command; `approval get` says `rejected` | `approval_page::a_second_reject_press_says_rejected_again` | Passed |
| The rest of the page, unchanged | the other 18 tests of `approval_page` | Passed |

## Run it again

```
. .dev/local.env && scripts/dev-db up
scripts/capped cargo build -p ledgerd -p tql && scripts/capped cargo test -p ledgerd --test approval_page
verification/M8/H2-second-press-mutations.sh
scripts/check
```

## Red and green

| Evidence | What it shows |
|---|---|
| `evidence/H2-second-press.red.log` | Before the fix: 19 pass, 1 fails, the APR-011 test, on a second Approve answered with a page titled "Rejected". The rejection test passes before the fix, as it should: it guards the other side |
| `evidence/H2-second-press.green.log` | After: 20 of 20 |
| `evidence/H2-second-press-mutations.red.log` | Five breaks, five caught (the first run) |
| `evidence/H2-workspace.green.log` | The whole `scripts/check`: all passed, 1083 cargo tests and 68 tool tests, the break anchors, the secret scan and the evidence audit |

A first red run (not kept) showed that the rejection test itself was wrong: it expected a rejection to record no
event, but a rejection records its own `approval.reject` event (nothing of the held command). The test and the case
now say so, and the red run above was captured after.

## The tests were tested

Five breaks in `H2-second-press-mutations.sh`, each caught (the first run):
- the second press looks for the status the table never holds (the fault itself);
- every second press says approved;
- every second press says rejected;
- the second press sent to the gate again, not answered from the request;
- the page words the second answer the other way round (`crates/ledgerd/src/page.rs`, a break only).

`scripts/check-break-anchors`: 1632 anchors, each found on exactly one line.

## Open

- A second press after an approval the gate refused (the held command no longer valid; the request is stored as
  `refused`, decided by the approver): the first press says "was not decided: <why>", the second says "is rejected:
  nothing of it is recorded". True that nothing is recorded, but not the same answer. Not changed here; a follow-up:
  treat only `committed` and `rejected` as already decided in `decide_on_page`, and let a `refused` one go to the gate
  again under the same key `page-<session id>`, whose kept refusal should give the first answer, proven by a test.
