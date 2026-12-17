# Verification report: M7, task 11a: the operator's commands on an install

| | |
|---|---|
| Milestone | M7 Shared services |
| Task | T11a of `docs/design/m7-shared-services.md` ("Task 11a in detail: the operator's commands on an install"; found drafting M7's hand check) |
| Cases | OPC-001 to 005 (`test-cases/phase-1-first-shop.md`, section 11); `ledgerd credential reset-owner`'s promise that the lost credential stops working (M3, OPERATING) |
| Date | 14 December 2026 |
| Verdict | **Passed.** `scripts/ledgerd --name` runs packs, jobs and a lost credential's reset on a real throwaway install: 36 of 36 checks; `ledgerd`'s init tests 6 of 6; 12 of 12 breaks caught (11 of 12 at the first run, the test then strengthened); M1's script that plants on `init.rs` run again: 12 of 12 caught. `scripts/check`: all passed (1042 tests) |

## What was built

- **`scripts/ledgerd --name <install> <ledgerd arguments>`** (new, beside `scripts/backup`):
  - It finds the install as `scripts/backup --name` does, and runs the image the install's service runs, once.
  - The run is locked as `scripts/install` runs `migrate`: `--rm`, no capabilities, no new privileges, a read-only
    file system, never pulled, on the install's network.
  - It gives one password, as a read-only file: the schema owner's, or the service's for `job run`.
  - A pack file is mounted alone, read-only, at `/run/pack/<its name>`.
  - `credential reset-owner` writes the install's `owner.credential` (600) through a fresh folder, and never prints it.
  - Refused: a bad name (64), no such install (78), `migrate`, `init`, `serve` (64), a pack file that is not there
    (4, before Docker), the caller's own `--credential-file` (64).
- **`ledgerd credential reset-owner`** (`crates/ledgerd/src/init.rs`): the new credential is issued and written first;
  then every other credential of the owner that still works is revoked through the gate, one `credential.revoke`
  event each. It says how many.
- **`docs/OPERATING.md`:** the install form of each operator command (packs, a job from a timer and after a restore, a
  lost credential), and what a reset now does.
- **The design:** the found items below; the cases' sentence corrected (the test is run by hand, as
  `install_test.sh` is).

## What it must do

| Case | Test | Result |
|---|---|---|
| OPC-001: a reference pack through the script: the dry run (nothing written), the install, the list, the upgrade to 1.1; a trade pack of its own rule installed and removed; the running service names the pack at once; the run locked, the service's image, the pack file and the owner's password as read-only files | `scripts/tests/ledgerd_test.sh` | Passed |
| OPC-002: `ref-trade-loose` refused through the script: exit 4, naming `ref.country.journal.limit`, no event written | `ledgerd_test.sh` | Passed |
| OPC-003: `job run verify` and `job run reconcile` on the install: exit 0; a job given the service's password file, not the owner's | `ledgerd_test.sh` | Passed |
| OPC-004: `credential reset-owner`: exit 0; a new credential in `owner.credential`, mode 600; it works; the old one is refused; the new one is not in the output | `ledgerd_test.sh` | Passed |
| No secret in any argument the script gave Docker; no password as an environment value; no container left behind | `ledgerd_test.sh` | Passed |
| OPC-005: a name with a slash 64; no install 78; `serve`, `migrate`, `init` 64; a pack file that is not there 4, with the script's words, no Docker run and nothing made at the path; the caller's `--credential-file` 64; no command 64; no container left | `ledgerd_test.sh` | Passed |
| The lost credential stops working after a reset, revoked through the gate as one event; a refused reset revokes nothing | `ledgerd/tests/init.rs`: `init_writes_the_owners_first_credential_to_a_file_of_its_own_and_never_prints_it` | Passed |

## Run it again

```
. .dev/local.env && scripts/dev-db up
scripts/capped cargo test -p ledgerd --test init
scripts/tests/ledgerd_test.sh                       # installs, runs and removes a throwaway install (a few minutes)
CARGO_INCREMENTAL=0 timeout 7200 verification/M7/T11a-operator-mutations.sh
CARGO_INCREMENTAL=0 timeout 7200 verification/M1/T8-first-day-mutations.sh
scripts/check
```

## Red and green

| Evidence | What it shows |
|---|---|
| `evidence/T11a-operator.red.log` | Before: the install ends well; every OPC behaviour fails, "scripts/ledgerd: No such file or directory". The checks that something is absent (no secret, no container left) pass with nothing run; the breaks show they bite |
| `evidence/T11a-reset.red.log` | Before: `ledgerd`'s init test fails at "the lost credential stops working" |
| `evidence/T11a-reset.green.log` | After: `ledgerd`'s init tests, 6 of 6 |
| `evidence/T11a-operator.green.log` | After: the operator test, 35 of 35, the image rebuilt with the new reset |
| `evidence/T11a-operator-mutations.red.log` | 12 planted bugs, 11 caught: "a pack file that is not there is sent" missed (below) |
| `evidence/T11a-operator-2.green.log` | The operator test with OPC-005 strengthened: 36 of 36 |
| `evidence/T11a-operator-mutations-2.red.log` | 12 planted bugs, 12 caught (exit 1 = every break caught) |
| `evidence/T11a-rerun-M1-T8-first-day.red.log` | M1's script that plants on `init.rs`, run again: 12 of 12 caught |

## The tests were tested

`verification/M7/T11a-operator-mutations.sh` plants 12 bugs, one at a time. **12 of 12 were caught**:
- on `reset-owner`, through `ledgerd`'s init test: the lost credential keeps working; the new credential is revoked
  with the others;
- on `scripts/ledgerd`, through its own test against a throwaway install: the pack file named by this machine's path;
  the owner's password given as a value; the file system writable; the container left behind; a job given the owner's
  password; `serve` let through; the new credential printed; the caller's own credential file taken; a pack file that
  is not there sent; a name that is not an install's name taken.

**Run again** (each plants on a file this task changed): M1's T8 (`init.rs`): 12 of 12 caught. No earlier
script plants on `scripts/ledgerd` (new) or the test files.
`scripts/check-break-anchors`: 1586, each found on exactly one line.

## What self-verification found

- **A lost owner's credential kept working after a reset: a gap since M3.** `reset-owner` issued a new credential
  and revoked nothing, though OPERATING said "the old one stops working". M3's test asked only that the new one work.
  The first green run's OPC-004 found it ("the old credential is refused" failed). `ledgerd`'s own test now asks for it
  (red, then green), and the reset revokes every other working credential of the owner, after the new one is written.
- **A job signs in as the service's role:** the first green run's `job run` stopped at "the setting
  LEDGER_DB_APP_PASSWORD is missing". The design had given every command the owner's password. The script gives a job
  the service's password file only, and a check asks for exactly that.
- **The first break run missed "a pack file that is not there is sent".** OPC-005 asked only for exit 4. Without the
  script's check, Docker makes a folder at the missing path and `ledgerd` refuses the folder, also with 4. The check
  now asks for the script's own words, no Docker run and nothing made at the path; the second run caught it.
- **My first fixture was wrong:** OPC-001 removed `ref-domain`, which `ref-country` (OPC-002) requires. The removal is
  now of a trade pack installed for it, as OPERATING's example has it.
- **The design said `scripts/check` would run the test.** It runs neither this test nor `install_test.sh`: each builds
  the images. The design now says the test is run by hand, with its evidence.

## Not covered

- **The https proxy's container** is not touched by the script: no operator command needs it.
- **A pack file's name** is kept inside (`/run/pack/<name>`); two files of one name in one command cannot happen (a
  command takes one file).
- **Docker run as root** (not rootless) is covered by the same `--user` rule as `scripts/install`, but this machine runs
  Docker rootless only, so the test sees the rootless form.
