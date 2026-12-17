# Verification report: a fix found while installing a test Ledger: an https install reached by an IP address refused every handshake

| | |
|---|---|
| Milestone | M8 Shop track: version 1 (the fault is M7 task 10a's: the https address, decision 0014) |
| Fix of | `verification/M7/T10a-tls.md`, found on 17 December 2026 by installing a Ledger with `--https` set to this machine's IP address |
| Date | 17 December 2026 |
| Design | `docs/design/m7-shared-services.md`, "Task 10a in detail" (unchanged: the address may be a name or an IP address) |
| Verdict | **Passed.** Red first: 4 of the install test's 90 checks failed, exactly the new checks of an address; green: 90 of 90; 2 breaks of 2 caught, and the test passes again on the code as it is; the whole check passes. A Ledger on this machine, installed with its IP address, answers `tql` by that address |

## What was wrong

- **An install made with `--https <an IP address>` answered no client.** `tql`, trusting the install's root, was told
  "could not agree a secure connection ... received fatal alert: InternalError"; OpenSSL got the same alert.
- **Why:** a TLS client that reaches a server by an IP address sends no server name (SNI): RFC 6066, section 3, allows
  only host names in it. The proxy chooses its certificate by that name; with none, it had no certificate to choose
  and ended the handshake. Its own certificate for the address was made and stored, and never used.
- **The tests did not see it.** The install's test uses `--https localhost`, a name, which every client sends. No test
  reached the proxy by an address. The install's usage names an address as allowed (`--https HOST`, checked as "a
  host name or an address").

## What was changed

- **`scripts/install`:** when the https host is an IPv4 address, the proxy's settings name it as the default server
  name (`default_sni`), so a client that names no server is given the address's certificate. A host name is unchanged.
  The TLS settings themselves are unchanged: TLS 1.3 only, the hybrid key exchange only.
- **`scripts/tests/install_test.sh`**, new checks, after the existing https checks: the install made again with
  `--https 127.0.0.1`; `tql` reaches the service by `https://127.0.0.1`; a client that names no server (OpenSSL
  3.5 with `-noservername`) gets the hybrid key exchange, and is still refused TLS 1.2 and the classic key exchange
  alone; the install made again with the name, and `tql` reaches it by the name.
- **Breaks:** `verification/M8/fix-install-ip-sni-mutations.sh`.

## What it must do

| Check | Before the fix (red) | After (green) |
|---|---|---|
| with `--https` an IP address, `tql` reaches the service by that address | fails: "received fatal alert: InternalError" | passes |
| a client that names no server gets the hybrid key exchange | fails | passes |
| and TLS 1.2 is still refused to it | fails | passes |
| and so is the classic key exchange alone | fails | passes |
| installed again with a name, `tql` reaches the service by the name | passes | passes |
| every other check of the install's test | 85 pass | 85 pass |

## Breaks (`verification/M8/fix-install-ip-sni-mutations.sh`: exit 1, every break caught; "restored: the tests pass again on the code as it is")

| Break | Result |
|---|---|
| an IP address gets no default server name | caught: the 4 checks of an address fail |
| the default server name is a name, not the address | caught: the same 4 fail |

## The whole check

`scripts/check`: passed, through the commit's own hook.

## Logs

`evidence/fix-install-ip-sni-red.log`, `evidence/fix-install-ip-sni-green.log`,
`evidence/fix-install-ip-sni-mutations.log`.
