# Verification report: M3, task 3: actors and credentials

| | |
|---|---|
| Milestone | M3 Access and structure |
| Task | T3 of `docs/design/m3-access-structure.md` |
| Date | 30 November 2026 |
| Verdict | **Verified**: every request from outside is signed in by a credential, or refused the same way and logged; the five sign-in cases of the task |

## What was built

- **Actors and credentials** (`migrations/0013_actors_credentials.sql`): actors gain a display name, a person they
  work for (agents only) and a status; `foundation.credential` keeps the SHA-256 of each secret, which the service
  role cannot read; `foundation.verify_credential` says who a credential belongs to, or nothing (unknown, wrong
  secret, revoked, expired, a disabled actor, an agent whose person is disabled). Ring 1C begins: the schema
  `control`, with the append-only `control.access_log`. Four doors: `kernel.add_actor`, `disable_actor`,
  `issue_credential`, `revoke_credential`; every change raises the access epoch.
- **The crate `ledger-control`** (ring 1C): `authenticate` turns a bearer credential into a `Principal` or "not
  permitted", and logs every failure with the credential's id, never its secret; secrets of 256 bits from the
  operating system.
- **The gate**: `actor.add`, `actor.disable`, `credential.issue` (the credential shown once, in the reply of the
  commit: never in the event, a replay or a preview), `credential.revoke`; `Gate::authenticate`; `Gate::run_as`, so
  the event names the actor who signed in. Registry version `m3.3`.
- **The service**: every path but `/v1/health` needs `Authorization: Bearer <credential>`; a refusal is HTTP 403,
  exit 5, "not permitted". `ledgerd init --credential-file <path>` issues the owner's first credential through the
  gate and writes it to a new file readable by its owner only; `ledgerd credential reset-owner` issues another.
- **`tql`** sends the credential from `LEDGER_CREDENTIAL`, else the file in `LEDGER_CREDENTIAL_FILE`, else
  `~/.config/tql/credential`; a file others can read is refused before anything is sent. It never prints it.
- **The secret scanner** learns Ledger's own credential, so none can be committed.

## What it must do

| Case | Test | Result |
|---|---|---|
| Actors | `actors.rs`, `actors_are_added_and_an_agent_works_for_one_person` (an agent needs one active person; a person works for no one; no new job; codes once; the owner and the job worker cannot be disabled; the job holds no credential) | Passed |
| A credential is shown once | `actors.rs`, `a_credential_is_shown_once_and_never_kept` (not in the event, a replay or a preview; the digest unreadable by the service role; it signs in) | Passed |
| ACC-003 | `actors.rs`, `acc_003_an_expired_or_revoked_credential_is_refused` | Passed |
| ACC-009 | `actors.rs`, `acc_009_no_credential_or_nonsense_is_refused_alike` (none, empty, nonsense, malformed, forged: the same words); `serve.rs`, `acc_009_without_a_credential_nothing_but_health_answers` (403, exit 5, nothing written; health open) | Passed |
| ACC-022 | `actors.rs`, `acc_022_failed_sign_ins_are_logged` (three rows; no secret kept) | Passed |
| ACC-023 | `actors.rs`, `acc_023_a_disabled_actor_is_refused_and_keeps_its_history` (the event names the actor who signed in) | Passed |
| ACC-024 (moved here from task 4) | `actors.rs`, `acc_024_an_agent_whose_person_is_disabled_is_refused` | Passed |
| The cache's freshness | `actors.rs`, `every_change_to_actors_and_credentials_raises_the_access_epoch` | Passed |
| The owner's credential | `init.rs`, `init_writes_the_owners_first_credential_to_a_file_of_its_own_and_never_prints_it` (mode 0600; an event; never printed; reset-owner refuses an existing file and gives a second working credential) | Passed |
| `tql` | `tql.rs`, `the_credential_goes_with_every_request_and_is_never_printed` (from the setting and from a file; a file others can read is refused, nothing sent) | Passed |
| The scanner | `scripts/tests/guard_test.sh`, BLD-009 "a credential of Ledger is refused" | Passed |
| Everything before, signed in | Every service test, W1-001 (the 28-day month through `tql`) and KER-017 (2,000 random commands through `tql`) now run with the owner's credential | Passed |

## Run it again

```
. .dev/local.env && scripts/dev-db up
scripts/capped cargo test -p ledger-gate --test actors --test holds -p ledger-control
scripts/capped cargo test -p ledgerd --test serve --test init --test migrate --test first_day --test property -p ledger-kernel --test schema
scripts/capped cargo test -p tql
bash scripts/tests/guard_test.sh
timeout 2400 verification/M3/T3-actors-mutations.sh
scripts/check
```

## Red and green

| Evidence | What it shows |
|---|---|
| `evidence/T3-actors.red.log` | Before the code: the gate's tests do not build: no `ledger_control`, no `Gate::authenticate`, `run_as` private |
| `evidence/T3-service.red.log` | Before the code: the service's tests fail (no credential table for the test's credential; the counts short; no `--credential-file`) |
| `evidence/T3-tql.red.log` | `tql` sends no credential (captured with `tql`'s change set aside; see below) |
| `evidence/T3-scan.red.log` | The scanner lets a Ledger credential through |
| `evidence/T3-actors.green.log`, `T3-service.green.log`, `T3-tql.green.log`, `T3-scan.green.log` | All pass, on the final code |
| `evidence/T3-check.green.log` | The whole check: 293 Rust tests, the crate graph (7 crates, 8 edges, all allowed), 44 guardrail tests, 33 tool tests, the secret scan, the evidence audit |

## The tests were tested

| Evidence | What it shows |
|---|---|
| `evidence/T3-actors-mutation.red.log` | Twelve breaks, twelve caught, on the first run: a revoked credential signing in; an expired one; a disabled actor; an agent whose person is disabled; the secret not compared; a built-in actor disabled; an agent working for an agent; the job worker holding a credential; a failed sign-in not logged; a command without a credential run as the owner; `tql` not sending it; `tql` reading a file others can read |

## What self-verification found

- **Two faults of mine, found by the tests.** `kernel.add_actor` read the person of a record that is filled only for
  an agent (the same slip as task 1); and two lists in tests were sorted by hand, wrongly. Fixed before green.
- **A red run thrown away, and one made again.** `tql`'s first red failed partly on a wrong count of mine (the fake
  service answers the registry itself and does not record it). Later, the scanner's new pattern found the test's
  false credential printed in that red log. Evidence is not edited, and the scanner is not weakened: the test now
  compares the credential without ever printing it, the old red was deleted with its manifest lines, and the red was
  captured again with `tql`'s change set aside (`git stash` of `crates/tql/src/main.rs` alone), then restored. So
  that red is later than the code was first written, and it is said here.
- **The scanner's own false alarm.** A variable named for a secret and assigned from the function that makes one
  read as "a password written out". The variable was renamed; the scanner was not loosened.
- **Every passing run and the breaks were captured again on the final code**, after those changes.
- **The design was corrected where the build settled it** (marked "as built, task 3"): the database computes the
  digest; the owner's credential only when a file is named, and `reset-owner`; `Gate::run` as the built-in owner
  in-process; no cache yet (one query a request) until grants make a principal costly; ACC-024 proven here.

## Not covered

- What an actor may do: every signed-in actor may still run every command. Roles, permissions and the agent's
  intersection are task 4.
- `on_behalf_of` in the event and the hash chain: task 4.
- Throttling repeated failed sign-ins (they are logged): M6.
- TLS: `ledgerd` still listens on this machine only.

## Screenshots

| Image | What it shows |
|---|---|
| `evidence/T3-*.red.png`, `evidence/T3-*.green.png` | Each part failing, then passing |
| `evidence/T3-actors-mutation.red.png` | The twelve breaks, each caught |
| `evidence/T3-check.green.png` | The whole check, all passed |
