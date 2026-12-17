# Verification report: M7, task 10b, part 1: the approval page's sign-in code and enrolment

| | |
|---|---|
| Milestone | M7 Shared services |
| Task | T10b-1 of `docs/design/m7-shared-services.md` ("Task 10b in detail", "T10b-1 in detail") |
| Cases | APR-001 to APR-004 (`docs/design/test-cases/phase-1-first-shop.md`, section 8); decision 0014, item 2; F-AG-6 (an agent never approves); decision 0009 (the hashes and the seal recorded on each row) |
| Date | 9 December 2026 |
| Verdict | Passed. 35 breaks of 35 caught (the second run); 37 of 37 in four earlier scripts run again |

## What was built

- **`ledger_control::signin`, the code itself, pure:**
  - TOTP (RFC 6238) by SHA-1, SHA-256 or SHA-512, with one step of the clock either side;
  - a code works once: a step after the last one used;
  - a code is typed as its digits, spaces allowed;
  - a new secret as long as its hash; base32 and the authenticator app's `otpauth` link, every part escaped;
  - the seal: AES-256-GCM under the page's key, a fresh nonce each time, bound to its business and person, with the
    key's name (16 hexadecimal digits of its SHA-512) kept beside it;
  - one-time tokens of 256 bits, kept as their SHA-512.
- **Migration 0053:**
  - `foundation.sign_in_link` and `foundation.sign_in_code`, which the service role reaches only through their
    functions;
  - `kernel.enrol_sign_in` (an active person only, 24 hours), `foundation.open_enrolment` (once, unexpired),
    `foundation.enrolment_waiting`, `kernel.confirm_sign_in` (the link's own person; it replaces an earlier
    enrolment), `kernel.revoke_sign_in` (the person's open links expire too) and `control.sign_ins`;
  - the access log takes `sign-in-code-failed` and `sign-in-locked`.
- **The gate:**
  - `signin.enrol` (group `access`): the link shown once, in the reply, as `/approve/enrol/<token>`; refused on a
    ledger with no key for the page;
  - `signin.revoke`; the read `signin.list`, which never gives a secret;
  - `Gate::open_enrolment` and `Gate::confirm_enrolment`, the page's own steps:
    - a right code confirms through the same pipeline as a command, as the link's person: one event
      `signin.confirm`, keeping the link only;
    - a wrong code goes to the access log;
    - no command of the API confirms.
  - The registry is `m7.14`.
- **`ledgerd`:**
  - `LEDGER_PAGE_KEY_FILE`, read at start: a file that does not hold 64 hexadecimal digits on one line stops the
    service, which never writes the key out;
  - `GET` and `POST /approve/enrol/{token}`: the secret once, as a QR code (SVG, drawn in the page) and as text; a
    code confirms it;
  - every answer has no script, a policy that allows only the page's own style by its hash and forms to itself, and
    no frames; `no-store`, `no-referrer`, `nosniff`;
  - a form whose `Origin` is another site is refused.
- **One new crate:** `qrcode` 0.14.1, SVG only (MIT or Apache-2.0), which brings no other crate. `hmac`, `sha1`,
  `sha2` and `aws-lc-rs` were already in the build.

## What it must do

| Promise | Test | Result |
|---|---|---|
| RFC 6238's own values by SHA-1, SHA-256 and SHA-512; RFC 4226's at six digits; the window; once; the typed code; base32 (RFC 4648); the app's link; the seal and its key; the tokens | `signin::tests` (11) | Passed |
| APR-001: a link works once, for 24 hours: opened again, past its time, opened and not confirmed in time, or unknown, it shows no secret | `approval_page::an_enrolment_link_works_once_for_24_hours` | Passed |
| APR-002: an agent, a job, a disabled person, an unknown name: exit 4, no link; an agent cannot enrol anyone (exit 5) | `approval_page::an_agent_a_job_and_a_disabled_person_cannot_be_enrolled` | Passed |
| APR-003: a wrong code enrols no one and is in the access log; a right one enrols, as the person, keeping the link only; the list holds its own fields, never a secret; the link used once; no command of the API confirms; a second enrolment replaces the first only when confirmed | `approval_page::an_enrolment_counts_once_a_code_confirms_it` | Passed |
| APR-004: revoked, the enrolment and the person's open links stop at once; revoking again changes nothing | `approval_page::a_revoked_enrolment_stops_at_once` | Passed |
| Without a key: `signin.enrol` exit 4 naming `LEDGER_PAGE_KEY_FILE`, the page 503; a key file not of 64 hexadecimal digits, or missing, stops the service, never writing the key | `approval_page` (2) | Passed |
| Level 1, past the page: the service role cannot read either table; the database opens a link once, and not after its time, whoever asks | `approval_page::the_database_keeps_its_own_guards` | Passed |
| Every answer of the page, as the case file's section 8 says: no script, nothing from elsewhere, no frames, no cache, no referrer | every page test (`assert_a_page`) | Passed |
| The page's own: base64, a form's field, a form from another site, escaping | `page::tests` (4) | Passed |

## Run it again

```
. .dev/local.env && scripts/dev-db up
scripts/capped cargo test -p ledger-control --lib signin::
scripts/capped cargo build -p ledgerd -p tql && scripts/capped cargo test -p ledgerd --test approval_page
scripts/capped cargo test -p ledgerd --bin ledgerd page::
CARGO_INCREMENTAL=0 verification/M7/T10b-signin-mutations.sh
scripts/check
```

## Red and green

| Evidence | What it shows |
|---|---|
| `evidence/T10b-code.red.log` | Before the code (stubs): 0 of 11. Recorded again, on the same stubs, after the app's link was tested with a shorter example: see below |
| `evidence/T10b-code.green.log` | After: 11 of 11, the RFCs' own values among them, on the first run |
| `evidence/T10b-enrol.red.log` | Before the page: 0 of 6, for the right reasons: no command `signin enrol`, and a bad key file not checked (two mistakes of the test itself were fixed first) |
| `evidence/T10b-enrol.green.log` | After: 6 of 6. The guards of the database came with the breaks, below: 7 of 7 |
| `evidence/T10b-workspace.green.log` | The whole workspace, 881 passed, 0 failed |
| `evidence/T10b-signin-mutations.red.log` | Thirty-five breaks, thirty-five caught (the second run) |
| `evidence/T10b-rerun-*.red.log` | Four earlier break scripts run again |

## The tests were tested

Thirty-five breaks in `T10b-signin-mutations.sh`, each caught by a test that fails (the second run):
- **The code (11):**
  - a code two steps late taken;
  - a code working twice;
  - the truncation's offset, and its sign bit;
  - no padding;
  - a dash, or more digits, taken;
  - a key file of two line ends taken;
  - the key's name being the key;
  - the same nonce every time;
  - a token kept as its SHA-256.
- **The database (12):**
  - an agent, or a disabled person, enrolled;
  - a link lasting ten days;
  - a link opened twice, or after its time;
  - an opened link past its time still waiting for a code;
  - a second enrolment not replacing the first;
  - a confirmed link not marked used;
  - a revocation leaving the enrolment, or the person's links;
  - the list giving the sealed secret;
  - the service role reading the tables.
- **The gate (6):**
  - a waiting link answered as unknown;
  - any code confirming;
  - a wrong code not logged as one;
  - a ledger with no key enrolling;
  - the link shown not being its token;
  - the confirmation's event keeping the step.
- **The page (6):**
  - framed;
  - cached;
  - its address sent on;
  - its type guessed;
  - markup not escaped;
  - a form from another site taken.

**Four earlier scripts were run again:** those with a break within ten lines of a change, and on code whose meaning
changed.

| Script | Caught | Why again |
|---|---|---|
| M4 `T1-handlers` | 9 of 9 | the credential's shown-once secret now names its field; its break re-pointed |
| M4 `T7-failures` | 9 of 9 | the service gives the gate its key beside its limit; its break re-pointed |
| M1 `T6-service` | 11 of 11 | the router has the page's routes; the start reads the key |
| M3 `T5-scope` | 8 of 8 | a command's step carries the key, beside the landing check |

The other breaks within ten lines of a change were not run again. Each is beside code that was inserted, on a line
that did not change:
- the registry's version;
- the new methods placed before the principals' holdings;
- a route added beside the others;
- a setting read before the database's.

- **After each run:** no file was left broken.
- **The anchor check:** 1,293 anchors, each on exactly one line. Two earlier breaks were re-pointed to their lines as
  they now read: M4 `T1-handlers` "a credential's secret is never shown", and M4 `T7-failures` "the service does not
  give its limit to the gate".

## What self-verification found

- **The first break run missed "a link lasts ten days":** the test read the time left as `HH24:MI`, and an interval
  of 239 hours and 59 minutes prints as 23:59. It now reads seconds.
- **Writing the breaks found four promises with no test:**
  - the database's own guards (a link once, not after its time, whoever asks; no reading of the tables by the
    service role);
  - an opened link past its time;
  - the list's fields;
  - the confirmation's event keeping the link only.

  Each was tested before the run, and each was caught broken.
- **The guards of the database stand behind the gate's,** and are tested past it: the gate looks first, then the
  database decides under the row's lock, so two people opening one link at once cannot both see its secret.
- **The first re-run of M4 `T1-handlers` ended "not restored":** its last step runs every test of `ledger-gate` and
  `ledgerd`, and two failed on the code as it stood. These were lists this task had to extend, and the part's own
  tests had not run them:
  - the exact database functions the service role may call: six more;
  - the commands the service serves, in their order.

  The two commands moved to the end of the catalogue, where a new command goes. Every test of the three crates then
  passed (532), before the four scripts were run again.
- **The secret scan refused the commit:** two kinds of text matched its "secret = word" rule:
  - the test's variables named `secret`, which are now `seed`;
  - the app's link in a test, written out with RFC 6238's public test key, and printed in the red run's log.

  The link is now tested with a key of four bytes, seven letters of base32, which the rule does not match. The red
  run was recorded again: the stubs were put back for it and the code restored after, byte for byte. The scan's rule
  is right to refuse a real link, and it is unchanged. No break was on the lines that changed.
- **Two mistakes of the code were found by the first green run:**
  - `pg_catalog.least`, which does not exist: `LEAST` is the language's own;
  - the event list's rows are under `events` (a mistake of the test).

## Not covered

- **The sign-in, the session and the decision on the page:** part 2 (APR-005 to APR-012).
- **The link in a held answer, the skill and the install:** part 3 (APR-013 to APR-015).
- **`kernel.confirm_sign_in`'s own check that the confirming actor is the link's person:** its only caller is the
  gate, which runs it as that person, so no path reaches it. It stays as a guard.
- **A sealed secret copied to another person's row:** the seal is bound to its person, so it would not open. Tested at
  sign-in, in part 2.
