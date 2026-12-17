# Verification report: a fix found in M7's hand check: the approval page refused a browser's own forms

| | |
|---|---|
| Milestone | M7 Shared services (the fault is task 10b's: the approval page, decision 0014, item 2) |
| Fix of | `verification/M7/T10b-page.md` and `T10b-signin.md`, found on 14 December 2026 by the rehearsal of M7's hand check, check 5 |
| Date | 14 December 2026 |
| Design | `docs/design/m7-shared-services.md`, "Task 10b in detail", every answer of the page (corrected in place); case APR-016 in `docs/design/test-cases/phase-1-first-shop.md` |
| Verdict | **Passed.** A real browser enrols, signs in and approves through the install's https proxy; the page's 19 tests pass, APR-016 among them; 3 breaks of 3 caught; task 10b's sign-in breaks run again: 35 of 35 caught, and the tests pass again on the code as it is |

## What was wrong

- **No browser could use the approval page.** Each answer of the page carried `Referrer-Policy: no-referrer`. Under
  that policy a browser sends the page's own forms with `Origin: null` (the Fetch standard, "serializing a request
  origin": the policy `no-referrer` makes the origin `null`, even for a request to the same site).
- **The page refuses `Origin: null`, as it must:** a page in a sandbox sends it too, and the check is there to refuse a
  form from elsewhere (case APR-012). So the enrolment's confirmation, the sign-in and the decision were all refused
  with "A form from another site is refused."
- **The tests did not see it.** They send the request by hand, with the `Origin` header they choose: none, or another
  site's. No test sent what a browser sends under the page's own policy.
- **Found by the hand check's rehearsal:** headless Chrome 154 on the install's https proxy, trusting its TLS leaf.
  Its first form was refused; the browser's own headers then showed `Origin: null` on the page's form
  (`evidence/fix-page-origin-browser-before.log`).

## What was changed

- **`Referrer-Policy: same-origin`** on every answer of the page (`crates/ledgerd/src/page.rs`, `guarded`). A browser
  then sends the page's forms with the page's own origin. A request to another site still carries no referrer, so a
  link's token never leaves the page's site; a request to the page itself carries its own address, which the page
  already has.
- **The check of the `Origin` is unchanged:** another site's origin, or `null`, is refused.
- **APR-016, a new test** (`crates/ledgerd/tests/approval_page.rs`, `a_browsers_own_forms_are_taken`). Each form of
  the page (the enrolment of a new person, the sign-in, the decision) is sent with the `Origin` a browser sends under the
  policy the page answered with: `null` under `no-referrer`, the page's own origin otherwise. Each is taken. Another
  site's origin and `null` are refused.
- **The header test** (`assert_a_page`) asks for `same-origin`.
- **Breaks:** `verification/M7/fix-page-origin-mutations.sh`.
- **One break of task 10b re-pointed:** "the page sends its address on" (`T10b-signin-mutations.sh`) changed the
  `no-referrer` line, which is no longer there (found by the check's BLD-012). It now turns `same-origin` into
  `origin`, which would send the page's address to other sites. The script was run again on the fix: 35 of 35 caught, and the tests pass again on the code as it is.

No migration. No command, input or read changed.

## What it must do

| Case | Test | Result |
|---|---|---|
| APR-016: the enrolment's confirmation, the sign-in and the decision, each with the `Origin` a browser sends under the page's policy, are taken (200, 303, 200); `Origin` of another site, or `null`, refused (403) | `a_browsers_own_forms_are_taken` | Passed |
| Every answer of the page: its policy, `no-store`, `Referrer-Policy: same-origin`, `nosniff`; no script, nothing from elsewhere | `assert_a_page`, in every test of the page | Passed |
| APR-012 and the other 17 tests of the page, unchanged | `crates/ledgerd/tests/approval_page.rs` | Passed (19 of 19) |
| A real browser, on the install's https proxy | Hand-check rehearsal, check 5 | Enrolled, signed in, approved (below) |

## In a real browser

The install `handcheck` was made again from this branch; nothing else changed (`scripts/install`, run again, replaced
the service's container only). Chrome 154 was used, headless, with its own profile, trusting the install's TLS leaf, at
`https://localhost:7443` (TLS 1.3, the hybrid exchange only), in a window of 430 by 932.

| Step | Before the fix | After the fix |
|---|---|---|
| The enrolment link, then the app's first code | Refused: "A form from another site is refused." | "owner is enrolled" |
| The request's link, the sign-in | Refused, the same | The request in plain words: the command, its lines, the rule that held it, who asked and for whom |
| Approve | Not reached | "APR-000002 is approved, and its command is recorded"; `tql approval get`: `committed`, `decided_by` owner, `proposed_by` mei-agent, `on_behalf_of` mei; the journal J-000006 posted |
| The headers of the page's own sign-in form | `Origin: null`, no `Referer` | `Origin: http://127.0.0.1:7461`, `Referer` the page itself |

## Found, not this fix's matter

- **A request held by a rule is decided by another person** (decision 0007): neither its proposer, nor the person an
  agent asked for. The owner could not decide APR-000001, asked by the owner's own agent: "owner proposed APR-000001:
  another person decides". That is the rule as designed and tested
  (`the_proposer_and_the_agents_person_are_refused_and_others_see_nothing`). The held answer said so already:
  `approvers: []`. The hand check now uses a second person, as the page's own tests do. For a business of one person it
  means a rule that asks for approval can hold a command that no one may decide. That question goes to M7's summary.
- **Which clients the https proxy takes:** this machine's `curl` and `node` (OpenSSL 3.0.13) are refused at the
  handshake; Chrome 154 and OpenSSL 3.5 (APR-015) are not. `docs/OPERATING.md` says that an older client is refused
  without naming any; M7's exit adds the names.

## Run it again

```
scripts/capped cargo test -p ledgerd --test approval_page
timeout 1800 verification/M7/fix-page-origin-mutations.sh
timeout 3000 verification/M7/T10b-signin-mutations.sh
scripts/check
```

## Red and green

| Evidence | What it shows |
|---|---|
| `evidence/fix-page-origin-browser-before.log`, `fix-page-origin-browser.red.png` | The rehearsal before the fix: each form refused; the browser's headers, `Origin: null` |
| `evidence/fix-page-origin.red.log` | APR-016 on the code as it was: the browser's own confirmation refused (403, "Origin null") |
| `evidence/fix-page-origin.green.log` | The page's 19 tests on the fix: 19 passed |
| `evidence/fix-page-origin-mutations.red.log` | The fix's 3 breaks: each makes a test fail (`no-referrer` again: 11 tests; `null` taken: APR-016; the `Origin` not read: APR-016 and APR-012) |
| `evidence/fix-page-origin-rerun-T10b-signin.red.log` | Task 10b's sign-in breaks, run again on the fix with the one re-pointed: 35 of 35 caught, and the tests pass again on the code as it is |
| `evidence/fix-page-origin-browser-after.log` | The rehearsal on the fix: enrolled, signed in, approved; the browser's headers, its own origin |
| `evidence/fix-page-origin-enrolled.green.png`, `-request.green.png`, `-approved.green.png` | The page as the browser drew it, after the fix |
