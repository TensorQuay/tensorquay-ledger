# Verification report: M7, task 7c: the install, on the same machine

| | |
|---|---|
| Milestone | M7 Shared services |
| Task | T7c of `docs/design/m7-shared-services.md` ("Task 7c in detail") |
| Cases | F-IN-1 ("One-command install on the shop's own machine"); architecture section 15; the part's done-when: "On a clean machine the command leaves a running service that `tql status` reaches" |
| Date | 7 December 2026 |
| Verdict | Passed. The install test passes 43 of 43 checks from clean; 36 breaks of 36 caught, and 46 of 46 in five earlier scripts run again |

## What was built

- **`scripts/install`:** one command, ten steps, each left as it is when already done:
  - the folder `~/.ledger/<name>/` (0700): settings without a secret, three passwords made here (one file each), the
    owner's credential, `tql`'s settings;
  - the images: PostgreSQL 18 (pinned) and `tensorquay-ledgerd:<version>`, made from the binaries built here
    (`deploy/ledgerd.Dockerfile`, Debian 13 slim, pinned), and made again when they or the Dockerfile change;
  - a Docker network and a volume of the install's own;
  - the database's container, on that network only, with no port on the machine;
  - `ledgerd migrate`; `ledgerd init` once, its credential copied out of its one-off container;
  - the service's container, its port published on 127.0.0.1 only;
  - `tql` copied out of the image, and a check: `/v1/health`, then `tql status`.
- **The containers run as the user who installed them,** with no capabilities, no new privileges, a read-only file
  system (the service) and never a pull.
- **`--remove`** keeps the record and the folder; **`--remove --delete-the-record`** deletes them too.
- **`LEDGER_LISTEN=container:<port>`:** every address of a container, taken only inside one (`/.dockerenv`,
  `/run/.containerenv`). The service says at start that it is reached only as far as its port is published. Every
  other address another machine could reach is refused as before.
- **`LEDGER_DB_<ROLE>_PASSWORD_FILE`:** a password given as a file of one line. Given both ways, it is refused; no
  error shows a file's text. A container's settings can be read by anyone who may inspect it, so each container is
  given only the one file it needs, read-only.
- **`scripts/backup --name <install> <file>`:** an install's record, from its folder and its database's container.
- **`docs/OPERATING.md`:** "Install on one machine", the two settings, a backup and an upgrade of an install.

## What it must do

| Promise | Test | Result |
|---|---|---|
| `container:<port>` inside a container is every address on that port; outside one it is refused naming the rule; port 0, an empty, a non-numeric, a too large, a spaced, a padded and a signed port are refused; other reachable addresses are refused inside a container too; an address of this machine is taken anywhere; a container is known by Docker's file and by Podman's | `serve::tests` (6) | Passed |
| `ledgerd serve` with `container:7460`, on a machine, stops with exit 78 and the rule's words | `the_container_form_is_refused_on_a_machine` | Passed |
| A password given as a file equals the value (a line's end taken off, also a Windows one); both ways refused; a file missing, empty, blank or of two lines refused by the setting's name, never showing its text; a missing password names both ways | `settings.rs` (4 new, 8 in all) | Passed |
| From clean, the install leaves two containers running, each restarted unless stopped; the database with no port, on the install's network only, from the pinned image; the service's port on 127.0.0.1 only; the service with no capabilities, no new privileges, a read-only file system, saying where it may be reached | `install_test.sh` | Passed |
| `tql status` with `tql.env` answers: the schema at the last migration, the registry the service's; the business the one named | `install_test.sh` | Passed |
| The folder 0700 and its files 0600; three passwords and the credential there, no password in `ledger.env`; none in the install's output, none in `docker inspect` of either container | `install_test.sh` | Passed |
| Run again: the same containers, the same credential, nothing written; a folder made loose made private again | `install_test.sh` | Passed |
| Restarted, the service answers with the record as it was; both stopped, the install starts them again in the same containers | `install_test.sh` | Passed |
| It answers at 127.0.0.1 and not at this machine's network address | `install_test.sh` | Passed |
| A business with no credential file stops the install, naming `reset-owner` | `install_test.sh` | Passed |
| Removed: containers and network gone, the volume and the folder kept; installed again, the same record; a backup by name restored into a new server verifies; removed with the record, nothing left | `install_test.sh` | Passed |

## Run it again

```
. .dev/local.env && scripts/dev-db up
scripts/capped cargo test -p ledgerd --bin ledgerd tests::
scripts/capped cargo test -p ledgerd --test serve
scripts/capped cargo test -p ledger-kernel --test settings
scripts/tests/install_test.sh
CARGO_INCREMENTAL=0 verification/M7/T7c-install-mutations.sh
scripts/check
```

## Red and green

| Evidence | What it shows |
|---|---|
| `evidence/T7c-listen-pure.red.log` | Before the container form: four pure tests fail, the two of the rule as it was pass |
| `evidence/T7c-listen-service.red.log` | Before it: `ledgerd serve` with `container:7460` is refused by the old words |
| `evidence/T7c-password-file.red.log` | Before the password file: the four new tests fail, the four old pass |
| `evidence/T7c-install.red.log` | Before the install: only the two checks of a clean machine pass |
| `evidence/T7c-listen-pure.green.log`, `T7c-listen-service.green.log`, `T7c-password-file.green.log` | After: 6 of 6, 19 of 19, 8 of 8 |
| `evidence/T7c-install.green.log` | After: the install test, 43 of 43 |
| `evidence/T7c-workspace.green.log` | After: the whole workspace, 810 passed, 0 failed |
| `evidence/T7c-install-mutations.red.log` | Thirty-six breaks, thirty-six caught (the second run; the first missed one, see below) |
| `evidence/T7c-rerun-*.red.log` | Five earlier break scripts run again |

## The tests were tested

Thirty-six breaks in `T7c-install-mutations.sh`, each caught by a test that fails (none by a build that fails):

- **The listen rule's form for a container (6):** taken on a machine; Docker's file, or Podman's, not taken as a
  container; port 0 taken; a port written loosely taken; the form listens on the container's loopback.
- **A password given as a file (7):** the file not read; both ways taken; a line's end kept, or a Windows one; a
  file of two lines, or an empty one, taken; a missing password naming one way only.
- **The install, its image and the backup (23),** each run through the real install test: the service saying
  nothing of where it may be reached; the image listening on its loopback; the port published on every address; the
  database given a port; either container not restarted; the service's file system writable; the containers keeping
  their capabilities, able to gain privileges, started with a pull, or run as the image's own user; the service's or
  the administrator's password in a container's settings; a password printed; the folder, the settings and passwords,
  or the credential made loose staying loose; `init` run on every install; a business without its credential going
  on; the service made again on every run; a removal deleting the record; a removal with the record leaving the
  folder; a backup by name reading the development database.

**Five earlier scripts were run again,** each because this task changed a function one of its breaks is in:

| Script | Caught | Why again |
|---|---|---|
| M1 `T6-service` | 11 of 11 | `serve::listen_address` and `serve::run` changed (the rule's form for a container, the start line) |
| M4 `T7-failures` | 9 of 9 | `serve::run` changed |
| M5 `T1-test-services` | 8 of 8 | `serve::run` changed |
| M6 `T5-restore` | 4 of 4 | `scripts/backup` gained `--name` |
| M7 `fix-night-services` | 14 of 14 | `serve::run` changed |

- **After each run:** no file left broken, no container, network, volume or folder left behind.
- **The anchor check:** 1,161 anchors, each on exactly one line.

## What self-verification found

- **A container's settings are shown to whoever may inspect it.** The design first gave the containers their
  passwords through `--env-file`; `docker inspect` shows every one. Passwords are now files, mounted read-only, one to
  each container that needs it, and `ledgerd` reads `LEDGER_DB_<ROLE>_PASSWORD_FILE`.
- **A stopped service was replaced, not started.** `docker port` is empty for a stopped container, so the install
  took the port as changed and made the container again. Found by the check "stopped, started again in the same
  containers", written before the break run; the install now reads the port the container was made with.
- **The image was not made again when only the Dockerfile changed:** its label held the binaries' digest alone. It now
  holds the Dockerfile's too.
- **A port closing down looked taken:** the install's probe bound the port without `SO_REUSEADDR`, so the connections
  of a removed service, still closing, made a second install refuse a free port. Docker's own listener takes the port
  with it, and so does the probe now.
- **Nine checks of the first install test could pass with nothing installed** (an empty list of secrets matches
  nothing; two empty values are equal). Each now asks first that the thing it checks exists; the red run passes only
  the two checks of a clean machine.
- **Modes set only when a file was made could not be broken alone:** the install now sets them on every run, and the
  test opens them before running again.
- **The commit's guard refused the first red log:** the test's scratch folder for installs was named `home`, so its
  path read like a private one. It is named `installs` now, and the red and green runs were recorded again (the
  break run's logs held no such path).
- **The first break run missed one break, and the break was at fault:** a password sent to standard error inside the
  `psql` here-document, whose output is thrown away, printed nothing. It was replaced by a password in the closing
  words, which the test catches.

## Not covered

- **Docker run as root (not rootless):** the install names the user's own number then; this machine runs Docker as
  its user, so only the rootless path is tested.
- **A machine without the Rust toolchain:** the release bundle (binaries and saved images) belongs to the release
  (decision 0010).
- **The https address the agent reaches,** and the agent's credential for it: waits on how the service speaks TLS
  (asked), and on T9.
- **`ledgerd credential reset-owner` run in the image:** named by the install and the guide, not run by a test here
  (it is tested without containers, in `crates/ledgerd/tests/init.rs`).
