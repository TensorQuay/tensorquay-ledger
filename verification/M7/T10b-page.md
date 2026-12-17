# Verification report: M7, task 10b, part 2: the approval page's sign-in, session and decision

| | |
|---|---|
| Milestone | M7 Shared services |
| Task | T10b-2 of `docs/design/m7-shared-services.md` ("Task 10b in detail", "T10b-2 in detail") |
| Cases | APR-005 to APR-012 (`docs/design/test-cases/phase-1-first-shop.md`, section 8); decision 0014, item 2; F-AG-6 (an agent never approves) |
| Date | 9 December 2026 |
| Verdict | Passed. 20 breaks of 20 caught (the first run); 46 of 46 in two earlier scripts run again |

## What was built

- **Migration 0054:**
  - `foundation.page_session`: one person, one request, 10 minutes; the session's token and its form's token kept
    as their SHA-512; its one decision. The service role reaches it only through its functions.
  - `foundation.sign_in_code_of`: what the gate needs to check a code, or `locked` or `none`, with nothing of the
    secret.
  - `foundation.record_sign_in`, under the row's lock:
    - a right step later than the last one used is taken;
    - anything else counts as a wrong code, written to the access log;
    - the fifth within 15 minutes locks the person out for 15 minutes, written as `sign-in-locked`.
  - `open_page_session`, `page_session_of`, `decide_page_session`.
- **The gate:**
  - `Gate::sign_in_on_page`: a session, or one refusal in the same words for anything wrong. The sealed secret opens
    only for its own person.
  - `Gate::page_session`, `Gate::page_request` (the request, only to those it names: its approvers, its proposer,
    the person an agent acted for), and `Gate::decide_on_page`:
    - `approval.approve` or `approval.reject` through `run_as`, as the person, under the key `page-<session>`;
    - the same decision sent again answers as the first; another is refused.
- **`ledgerd`:**
  - `GET` and `POST /approve/{request}`: the sign-in form, then the request in plain words;
  - `POST /approve/{request}/decision`;
  - the session's cookie: `HttpOnly; Secure; SameSite=Strict`, for that request's path, for 10 minutes;
  - the form carries a token made from the session's;
  - every answer, the sign-in's redirect too, carries the page's policy and headers.

## What it must do

| Promise | Test | Result |
|---|---|---|
| APR-005: before sign-in, the request's number only; an unknown name, a disabled person, an agent and a wrong code are refused alike, with no session and nothing of the request | `approval_page::nothing_of_the_request_shows_before_sign_in` | Passed |
| APR-006: a code works once (the window of the clock: `signin::tests`, part 1) | `approval_page::a_code_works_once` | Passed |
| APR-007: five wrong codes lock the person out; the right code is refused while locked, in the same words; each refusal and the lockout are in the access log; 15 minutes later, the right code works | `approval_page::five_wrong_codes_lock_the_person_out_for_15_minutes` | Passed |
| APR-008: a session lasts 10 minutes and serves one request: another request's page shows nothing and decides nothing; another decision after one is refused (sign in again); past its time, nothing | `approval_page::a_session_serves_one_person_one_request_for_10_minutes` | Passed |
| APR-009 and APR-011: an approval from the page is recorded as `tql`'s is (the agent as actor, the owner as approver), one event; the same form again answers the same, still one event | `approval_page::an_approval_from_the_page_is_the_gates_own` | Passed |
| APR-010: the agent's person sees the request and is refused in the gate's own words, the request still waiting; a person it does not name sees nothing of it | `approval_page::the_proposer_and_the_agents_person_are_refused_and_others_see_nothing` | Passed |
| APR-012: another site's `Origin`, a wrong form token, no form token, no session: nothing decided | `approval_page::a_post_from_another_site_or_without_the_forms_token_decides_nothing` | Passed |
| A sealed secret moved to another person's row signs no one in | `approval_page::a_secret_moved_to_another_persons_row_signs_no_one_in` | Passed |
| Level 1, past the gate: no reading of the sessions by the service role; a step already used, or a right step while locked out, refused by the database; nothing of a locked-out person's secret given | `approval_page::the_database_counts_each_code_once_and_keeps_the_lock_whoever_asks` | Passed |
| Every answer of the page: no script, nothing from elsewhere, no frames, no cache, no referrer | every page test (`assert_a_page`) | Passed |

## Run it again

```
. .dev/local.env && scripts/dev-db up
scripts/capped cargo build -p ledgerd -p tql && scripts/capped cargo test -p ledgerd --test approval_page
CARGO_INCREMENTAL=0 verification/M7/T10b-page-mutations.sh
scripts/check
```

## Red and green

| Evidence | What it shows |
|---|---|
| `evidence/T10b-page.red.log` | Before the page: part 1's 7 pass, part 2's 8 fail, each for want of the route |
| `evidence/T10b-page.green.log` | After: all of them, with the tests the breaks asked for, 16 of 16 |
| `evidence/T10b2-workspace.green.log` | The whole workspace, 890 passed, 0 failed |
| `evidence/T10b-page-mutations.red.log` | Twenty breaks, twenty caught (the first run) |
| `evidence/T10b2-rerun-*.red.log` | Two earlier break scripts run again |

## The tests were tested

Twenty breaks in `T10b-page-mutations.sh`, each caught (the first run):
- **The database (13):**
  - fifty wrong codes to lock, not five;
  - a lock that ends at once;
  - wrong codes never counted past one;
  - a step already used taken;
  - a right step taken while locked out;
  - a locked-out person's secret given;
  - a session of ten hours;
  - a session serving every request;
  - one past its time;
  - any form token taken;
  - another decision taken as the same;
  - a decision not kept;
  - the service role reading the sessions.
- **The gate (5):**
  - anyone signed in seeing the request;
  - a form not the session's own deciding;
  - a wrong code opening a session;
  - a second press asking the gate again;
  - a sealed secret opening for anyone's row.
- **The page (2):**
  - the cookie readable by a script;
  - the form carrying the session's token instead of its form token.

**Two earlier scripts were run again:**

| Script | Caught | Why again |
|---|---|---|
| M7 `T10b-signin` | 35 of 35 | the page's headers moved into one helper, which the redirect uses too |
| M1 `T6-service` | 11 of 11 | the router has the page's routes |

The other breaks within ten lines of a change were not run again: each is beside a route that was added, on a line that
did not change (M4 `T8-tql`, M6 `T3-bypass`, M7 `T9c-mcp`).

- **After each run:** no file was left broken.
- **The anchor check:** 1,313 anchors, each on exactly one line.

## What self-verification found

- **A session opened every request's page.** In a function of SQL, a column wins over a parameter of the same name,
  so `p.request = request` compared the column with itself. The parameters are named apart.
- **The gate cannot replay an approval:** an approval is recorded as the held command's own event, under the
  approver's key but in the proposer's name. The same key sent again reads as another request's: "the key ... was used
  for another request".
  - The page answers a repeated decision from the request's state: decided by this person, it says the same again.
  - `tql approval approve` sent twice with one key gets the same conflict. That was so before this task, and it is
    written down here for the gate to answer with the first approval.
- **A refusal while locked out is written to the access log too:** six refusals for five wrong codes and the right one
  sent while locked, as the access log keeps every refusal.
- **Writing the breaks found three promises with no test:**
  - the database's own guards (a step already used, a right step while locked out, nothing of a locked-out person's
    secret, no reading of the sessions);
  - the session's 10 minutes;
  - a wrong form token.
- **A break that would have broken the migration was rewritten:** replacing an `update` with `perform` left its
  `where` behind, so every test would have failed for the wrong reason.
- **The sign-in's redirect had only two of the page's headers.** All of them come from one helper now. That also kept
  part 1's breaks each on a single line.

## Not covered

- **The link in a held answer, the skill and the install:** part 3 (APR-013 to APR-015).
- **The gate's two guards of a code, the gate's and the database's:** the database's is tested past the gate. The
  gate's, `totp.check` with the last step used, is the first line. A break of it alone is answered by the database,
  so no single break can show it.
- **The page in Chinese,** and a list of every request waiting for a person: later.
