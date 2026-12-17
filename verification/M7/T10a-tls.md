# Verification report: M7, task 10a: TLS in front of the ledger

| | |
|---|---|
| Milestone | M7 Shared services |
| Task | T10a of `docs/design/m7-shared-services.md` ("Task 10a in detail") |
| Cases | Decision 0014, item 2 (TLS by a proxy in front of `ledgerd`); decision 0009, rule 1 (TLS 1.3, the hybrid key exchange); decision D10 (the agent reaches the ledger at one exact https address) |
| Date | 9 December 2026 |
| Verdict | Passed. 27 breaks of 27 caught (the second run); 52 of 52 in two earlier scripts run again |

## What was built

- **`scripts/install --https <host> [--https-address <address>] [--https-port <port>]`** adds a proxy in front of the
  service, the container `ledger-<name>-tls`:
  - **Locked down like the others:** run as the installing user, with no capabilities, no new privileges, a read-only
    file system, no pull, and a restart unless stopped. It is on the install's network.
  - **Published on one address only:** the one given, `127.0.0.1` by default, and never `0.0.0.0`.
  - **Its port is probed before anything changes,** unless the proxy already publishes it.
  - **TLS 1.3 only, with the hybrid key exchange `X25519MLKEM768` only.** Caddy's `tls internal` makes its own
    certificate authority, which it keeps in the volume `ledger-<name>-tls`.
  - **The proxy's settings,** a `Caddyfile` in the install's folder (0600): admin off, no redirect, no trust store
    install, no saved copy of the settings, one site, `reverse_proxy ledger-<name>:7460`.
- **`deploy/ledger-tls.Dockerfile`:** Caddy v2.10.2, pinned by its digest, with its binary copied plain. The image's
  binary carries a file capability, and such a binary cannot start in a container with none. The install makes the
  image when the file changes (a label holds its digest).
- **`tls-root.crt`:** the authority's root, copied to the install's folder for the machines that are to trust the
  ledger. Its last check runs `tql status` over https with it.
- **Running the install again:**
  - it keeps the same proxy when nothing changed;
  - it makes a new one when the image, the name, the address or the port changed, and keeps the authority;
  - without `--https`, it removes the proxy and keeps the authority.
- **Removing the install:** `--remove` removes the proxy, and `--delete-the-record` deletes the authority too.
- **`tql`'s words for a machine that trusts no authority:** "this machine trusts no certificate authority at all",
  naming `SSL_CERT_FILE` and `tls-root.crt`. It used to say it "could not agree a secure connection".
- **`docs/OPERATING.md`:**
  - a new section, "Over https, for the shop's other machines";
  - the agent's credential (step 4) now points to it;
  - the line saying the service must stay on 127.0.0.1 until it speaks TLS is replaced.

## What it must do

| Promise | Test | Result |
|---|---|---|
| The proxy runs, restarted unless stopped, with no capabilities, no new privileges and a read-only file system, on the install's network | `install_test.sh` (6 checks) | Passed |
| Its port is published on the address given only; `0.0.0.0` is refused (exit 64, "every address"); a port in use stops the install with the proxy untouched | `install_test.sh` (3) | Passed |
| `tql` over https, trusting `tls-root.crt`, reaches the same service; with an empty store it says "not trusted" | `install_test.sh` (2) | Passed |
| Plain http to the port gets no ledger answer; a TLS 1.2 client is refused, for its version (alert 70); a client of the classic exchange only is refused; the handshake answers (the refusals are not a closed port) | `install_test.sh` (5) | Passed |
| The proxy listens on its one port only; its admin endpoint is off; its log holds no error | `install_test.sh` (3) | Passed |
| Run again: the same proxy; stopped, the install starts it again, the same container; the folder's files made loose are 0600 again (the `Caddyfile` and the root among them) | `install_test.sh` (3) | Passed |
| Without `--https`: the proxy removed, its authority kept, the service still answering; with `--https` again: the same root, and `tql` through it | `install_test.sh` (5) | Passed |
| Removed: no proxy, the authority kept; installed again: the same root; removed with the record: no authority | `install_test.sh` (4) | Passed |
| A machine that trusts no authority is told so, with where to find one | `tql::a_machine_that_trusts_no_authority_is_told_so` | Passed |

## Run it again

```
. .dev/local.env
scripts/tests/install_test.sh
scripts/capped cargo test -p tql --test tql
CARGO_INCREMENTAL=0 verification/M7/T10a-tls-mutations.sh
scripts/check
```

## Red and green

| Evidence | What it shows |
|---|---|
| `evidence/T10a-tql-no-authority.red.log` | Before the words: an empty store gives "could not agree a secure connection" |
| `evidence/T10a-tql-no-authority.green.log` | After: all of `tql`'s tests, 66 of 66 |
| `evidence/T10a-install.red.log` | Before the proxy: 5 checks pass, 56 fail. The 5 are the two clean checks and three refusals that hold when nothing listens; the "handshake answers" check fails, guarding them |
| `evidence/T10a-install.green.log` | After: 69 of 69, with the checks added while the breaks were written (a port in use, `0.0.0.0`, a stopped proxy, no `--https`, the admin endpoint) |
| `evidence/T10a-proxy-log.red.log` | Three checks added after the first break run: the proxy's log holds two errors (71 passed, 1 failed) |
| `evidence/T10a-proxy-log.green.log` | After two settings: 72 of 72 |
| `evidence/T10a-workspace.green.log` | The whole workspace, 859 passed, 0 failed |
| `evidence/T10a-tls-mutations.red.log` | Twenty-seven breaks, twenty-seven caught (the second run) |
| `evidence/T10a-rerun-*.red.log` | Two earlier break scripts run again |

## The tests were tested

Twenty-seven breaks in `T10a-tls-mutations.sh`, each caught by a test that fails (the second run):
- **`tql` (1):** a machine that trusts no authority told only "not trusted".
- **The proxy's settings (8):**
  - TLS 1.2 allowed;
  - the classic key exchange allowed;
  - the admin endpoint on;
  - plain http redirected, on a port of its own;
  - the root put into the container's trust store;
  - a copy of the settings saved;
  - requests passed to another port;
  - the settings left readable to others.
- **The proxy's container (10):**
  - its port published on every address;
  - its capabilities kept;
  - new privileges allowed;
  - a writable file system;
  - no restart;
  - the authority kept in the container, not its volume;
  - the proxy made again on every run;
  - a stopped proxy not started;
  - the root not copied;
  - the root left readable to others.
- **Its address and port (3):** `0.0.0.0` taken; a port in use taken; the proxy's own port counted as in use.
- **Without `--https`, and removed (4):**
  - without `--https`, the proxy stays;
  - a removal leaves the proxy;
  - a removal deletes the authority;
  - a removal with the record keeps it.
- **The image (1):** the binary keeps its file capability.

**Two earlier scripts were run again,** because this task changed a function where some of their breaks are:

| Script | Caught | Why again |
|---|---|---|
| M7 `T7c-install` | 36 of 36 | `scripts/install`: the removal, the port probe, the service's step and the summary changed around its breaks |
| M7 `T9a-agent-tql` | 16 of 16 | `tql`'s `tls_problem` gained an arm |

- **After each run:** no file was left broken.
- **The anchor check:** 1,258 anchors, each on exactly one line.

## What self-verification found

- **The proxy logged two errors at every start,** and every check still passed:
  - it tried to put its root into the container's trust store, a read-only file system;
  - it tried to save a copy of its settings, in a folder it may not make.

  The design's probe had set `XDG_CONFIG_HOME=/data/config` for the second one. That did nothing: `/data` belongs to
  the image's root user, and only `/data/caddy` is writable. It was found because the break "settings written outside
  the volume" went unnoticed. The settings now say `skip_install_trust` and `persist_config off`, the line is gone from
  the image, and a test holds the log to no error.
- **"TLS 1.2 allowed" went unnoticed, because the curves alone refuse a TLS 1.2 client:** it has no ML-KEM exchange.
  The test now checks why it is refused, by the alert: "protocol version" for the version, "handshake failure" for
  the exchange.
- **"Redirects on" went unnoticed:** it opens port 80 inside the container, which is not published. A test now holds
  the proxy to its one port. Docker's own name server (127.0.0.11) is in every container on a network of its own,
  and is set aside.
- **Writing the breaks found five promises with no test:**
  - a port in use;
  - `0.0.0.0`;
  - a stopped proxy;
  - no `--https`;
  - the admin endpoint.

  Eight checks were added before the first break run, and each was then caught broken.
- **A cached run of the install's test takes about 16 seconds,** so the twenty-seven breaks ran in about twelve
  minutes.

## Not covered

- **A certificate from a public authority (Let's Encrypt)** for a name reached from the internet: later, if a shop asks.
- **The approval page** (task 10b), which this proxy will also serve.
- **TensorQuay Agent's own gateway trusting the root:** its machine's set-up, in the guide for the person
  (`docs/OPERATING.md`). It is tested with the gateway's stand-in in task 9a.
- **A client of the hybrid exchange other than `tql`:** this machine's `openssl` (3.0) has no ML-KEM.
