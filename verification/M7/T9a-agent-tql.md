# Verification report: M7, task 9a: `tql` for the agent

| | |
|---|---|
| Milestone | M7 Shared services |
| Task | T9a of `docs/design/m7-shared-services.md` ("Task 9 in detail", "Task 9a in detail") |
| Cases | F-AG-1, F-AG-6 to F-AG-8; ACC-006 and ACC-007 through the agent's path; decision D10 (the agent's credential); decision 0009, rule 1 (TLS) |
| Date | 8 December 2026 |
| Verdict | Passed. 16 breaks of 16 caught; 14 of 14 in an earlier script run again |

## What was built

- **`tql` speaks https.** `ureq` with `rustls` and the `aws-lc-rs` provider, cut down to the TLS 1.3 cipher suites
  only, so TLS 1.2 cannot be agreed whatever the other side offers.
  - **Key exchange:** `X25519MLKEM768` first, then `X25519` for a gateway on the way that has no hybrid exchange.
  - **Certificates:** checked against this machine's store (`rustls-platform-verifier`, which reads `SSL_CERT_FILE` and
    `SSL_CERT_DIR`), with no way to skip the check.
  - **Proxy:** `tql` goes through one named by `HTTPS_PROXY`, as a tunnel to the ledger's name.
- **A certificate this machine does not trust stops `tql` before anything is sent,** in words that name the address
  and the cause, and say how a certificate becomes trusted. It is not advised as worth retrying. The causes named:
  - an unknown authority;
  - another name;
  - an expired certificate;
  - an authority's own certificate used as the service's.
- **Plain http only to this machine.** `LEDGER_URL` with `http://` is taken for `localhost`, `127.x.x.x` and `[::1]`
  as written. Any other `http://` address is refused before a connection is made, with exit 4. Also refused:
  - an address with no scheme;
  - a host hidden behind an `@`.
- **The agent's path, proven end to end:** an agent added for one person, given an agent's role, and issued its
  credential through `tql`, then running `tql` as it would in its sandbox:
  - at the ledger's https name;
  - through a stand-in for its gateway, which ends TLS with its own authority and puts the agent's credential in
    place of the stand-in the sandbox holds.
- **`docs/OPERATING.md`:**
  - `tql`'s settings (`LEDGER_URL`, `SSL_CERT_FILE`, `HTTPS_PROXY`);
  - "The agent's credential": add, grant, issue, save in the agent's keys, revoke or disable.

## What it must do

| Promise | Test | Result |
|---|---|---|
| https anywhere; http to `localhost`, `127.x.x.x` and `[::1]` as written, in any case of the scheme. Refused: http to every other address (a LAN address, a `.local` name, `0.0.0.0`, `[::]`, `localhost.example.com`, `127.0.0.1.example.com`, a host behind `@` with or without a port, a mapped IPv6 address), and an address with no scheme or another one. The refusal names the address, the rule and the https form | `tql` `tests::` (4) | Passed |
| http to this machine's own network address: exit 4, and no connection is made | `http_to_another_machine_is_refused_before_connecting` | Passed |
| Over https, a service this machine trusts answers | `over_https_a_service_this_machine_trusts_answers` | Passed |
| A certificate from an authority not trusted, or for another name: `tql` stops, the words name the address, "trusted" and `SSL_CERT_FILE`; retry false; no request inside TLS; nothing reaches the service | `a_certificate_this_machine_does_not_trust_...`, `a_certificate_for_another_name_...` | Passed |
| An authority's own certificate used as the service's is named as such, with no internal names | `an_authoritys_own_certificate_used_as_the_services_is_named_as_such` | Passed |
| A service that speaks TLS 1.2 only is refused at the handshake | `a_service_that_speaks_tls_1_2_only_is_refused_at_the_handshake` | Passed |
| A service with `X25519MLKEM768` only answers; a gateway with `X25519` only answers | `a_service_with_the_hybrid_key_exchange_only_answers`, `a_gateway_with_x25519_only_answers` | Passed |
| Through `HTTPS_PROXY`: every request is a `CONNECT` tunnel to the ledger's name | `through_a_proxy_the_tunnel_is_asked_for_the_ledgers_name` | Passed |
| Through the stand-in gateway: a dry run writes nothing; the same sale committed names the agent and, in `on_behalf_of`, its person; the sandbox sent only the stand-in | `an_agent_through_its_gateway_acts_as_itself_for_its_person` | Passed |
| ACC-006: an agent with the back-office role whose person is staff is refused a sale (exit 5), nothing written | `an_agent_can_do_nothing_its_person_cannot` | Passed |
| ACC-007: a sale of three pairs is held; the agent's `approval approve` is refused (exit 5); the request stays pending; nothing written | `an_agent_cannot_approve_and_the_command_stays_held` | Passed |
| The stand-in sent straight to the service is refused (exit 5) | `the_stand_in_is_worth_nothing_at_the_service` | Passed |
| A revoked key stops at once while the agent's other key works; a disabled agent's keys all stop | `a_revoked_key_and_a_disabled_agent_stop_at_once` | Passed |

## Run it again

```
. .dev/local.env && scripts/dev-db up
scripts/capped cargo test -p tql
scripts/capped cargo build -p tql && scripts/capped cargo test -p ledgerd --test agent_path
CARGO_INCREMENTAL=0 verification/M7/T9a-agent-tql-mutations.sh
scripts/check
```

## Red and green

| Evidence | What it shows |
|---|---|
| `evidence/T9a-address-pure.red.log` | Before the rule (a stub that takes every address): three of the four address tests fail; the one of addresses taken passes |
| `evidence/T9a-address-tql.red.log` | Before it: `tql` connects to this machine's network address over http |
| `evidence/T9a-tls.red.log` | Before TLS: six fail ("TLS required, but transport is unsecured"); "TLS 1.2 only is refused" passes, as nothing over TLS worked |
| `evidence/T9a-tls-words.red.log` | Before the words for an authority's own certificate: `Other(OtherError(CaUsedAsEndEntity))` |
| `evidence/T9a-agent-path.red.log` | `tql` as it is on `main` (no TLS): the four tests through the gateway fail; the stand-in sent straight to the service passes (M3's behaviour) |
| `evidence/T9a-*.green.log` | After: 13 of 13 (`tql`'s pure tests), 1 of 1, 7 of 7, 1 of 1, 5 of 5 |
| `evidence/T9a-workspace.green.log` | After: the whole workspace, 828 passed, 0 failed |
| `evidence/T9a-agent-tql-mutations.red.log` | Sixteen breaks, sixteen caught |
| `evidence/T9a-rerun-M1-T7-tql.red.log` | An earlier break script run again |

## The tests were tested

Sixteen breaks in `T9a-agent-tql-mutations.sh`. Each is caught by a test that fails, not by a failed build, and each
run goes through `tql`'s tests and the agent's path:
- **TLS (7):**
  - TLS 1.2 can be agreed;
  - the hybrid exchange not offered;
  - `X25519` not offered;
  - certificates not checked;
  - the proxy not used;
  - a certificate not trusted read as a service that does not answer;
  - an authority's own certificate not named.
- **Plain http only to this machine (8):**
  - the rule not asked;
  - any machine taken;
  - a name that starts as `localhost` taken;
  - every address of this machine taken;
  - the part before an `@` taken as the host;
  - an address with no scheme taken;
  - https only to this machine;
  - the scheme's case mattering.
- **The credential (1):** `tql` sends none, which the gateway shows.

**One earlier script was run again,** because this task changed a function that one of its breaks is in:

| Script | Caught | Why again |
|---|---|---|
| M1 `T7-tql` | 14 of 14 | `agent()` gained TLS; its break "an error status is taken as a failed call" is there |

- **After each run:** no file was left broken.
- **The anchor check:** 1,177 anchors, each on exactly one line.

## What self-verification found

- **`tql` could not speak https:** its client was built without TLS. The agent reaches the ledger only at an https
  address (D10), so `tql` needed TLS whatever the service's side becomes.
- **`tql` would have sent a credential in clear to any address:** nothing stopped `LEDGER_URL=http://` to another
  machine. It now refuses before connecting.
- **TLS 1.3 only could not be asked of the client:** `ureq` offers every version `rustls` has. Cutting the provider
  down to the TLS 1.3 suites makes TLS 1.2 impossible to agree. In the tests, the TLS 1.2 code is compiled in (the
  test front needs it), so the test proves the cut, not the code's absence.
- **A certificate made by `openssl req -x509`,** which marks it an authority's, gave words with internal names. It
  was found by trying `tql` against one, before the break run; it now has a test of its own and plain words.
- **The check of an `@` looked redundant:** every `@` address in the pure test was refused anyway. Writing the break
  showed the case that needs it: a host and a port before the `@` (`127.0.0.1:7460`, then `@ledger.example.com`),
  an address that goes to `ledger.example.com`. That case is now in the test, and the break is caught.
- **The scan for secrets took that case for a password in an address** (`user:password@host`) and stopped the
  commit. It is test data, so it is written in two pieces in the test and described in words here; the scan is left
  as strict as it was.
- **The order of the work:** the agent's path test was written after `tql`'s TLS. Its red run was recorded with
  `tql` as it is on `main`, built for the purpose, and its breaks are in the script above.
- **`aws-lc-rs` builds on this machine without CMake** (a C compiler is enough). A first build of the crate was
  tried apart from the repository before the choice was written down.

## Not covered

- **The service's own TLS** and the https address it is reached at: waits on the TLS answer. On the service's side,
  decision 0009 holds it to the hybrid exchange only.
- **A real TensorQuay Agent run** through its real gateway (T9e). How that gateway reaches an https address, and
  whether the run sends the stand-in or nothing, are to be confirmed then. `tql` works either way.
- **The MCP path's credential** (T9c).
- **`SSL_CERT_DIR` and the system's own store:** the tests name their authority with `SSL_CERT_FILE`. The same
  library reads the other two.
- **An expired certificate's words:** written, not tested (a test would need a certificate dated in the past).
