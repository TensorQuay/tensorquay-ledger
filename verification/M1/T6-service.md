# Verification report: M1, task 6: the service

| | |
|---|---|
| Milestone | M1 Walking skeleton |
| Task | T6 of `docs/design/m1-walking-skeleton.md` |
| Date | 28 November 2026 |
| Verdict | **Verified**, with the limits listed under "Not covered" |

## What was built

`ledgerd serve`, in `crates/ledgerd/src/serve.rs`: the HTTP interface of section 6 of the design, with `axum` 0.8.9
and `tokio` as decision 0005 chose (HTTP/1 only, no TLS in M1).

- **Where it listens.** `LEDGER_LISTEN` (default `127.0.0.1:7460`) must be an IP address of this machine, the loopback
  address. Anything else (every address, a network address, a host name) is refused at start with exit 78 and a
  message that says why: until there are credentials (M3), nothing beyond this machine may reach the service.
- **Who it signs in as.** The service role, from the environment at run time. A missing setting is named; exit 78.
- **What it answers.**

| | |
|---|---|
| `GET /v1/health` | The service and its database (one query) |
| `GET /v1/commands` | The registry |
| `POST /v1/commands/{name}` | A command through the gate. `?dry_run=true` for a preview, which needs no key; a commit needs `Idempotency-Key` |
| `GET /v1/reads/{name}` | A read; its inputs from the query |
| Anything else | The envelope, with 404 for a path and 405 for a method |

- **The status of each outcome.** 200 done or preview; 400 invalid input; 422 refused by a rule; 409 conflict;
  202 waiting for approval and 403 not permitted (later milestones); 500 an unexpected error.
- **Stopping.** SIGTERM (a service manager) or SIGINT (a person) stops it after the requests in flight; exit 0.

## What it must do

| Case | Test (in `crates/ledgerd/tests/serve.rs`, the real program over plain HTTP) | Result |
|---|---|---|
| Health, and a clean stop | `health_says_the_service_and_its_database_are_there` | Passed |
| The registry | `the_registry_is_served` | Passed |
| Command, preview, replay, reads | `a_command_its_preview_and_a_read_over_http` (one event after a preview, a commit, a replay and a keyless preview) | Passed |
| The status of each outcome | `each_outcome_has_its_http_status` (409, 400, 422) | Passed |
| GAT-026 | `gat_026_every_reply_is_the_envelope`: eleven kinds of request, among them an unknown path, a wrong method, a body that is not JSON, an unknown field, no body and a dry run that is neither true nor false. Each answer has `ok`, `type`, `schema_version` and `correlation_id`, reads back as an envelope, and `ok` agrees with the status | Passed |
| This machine only, at start | `an_address_beyond_this_machine_is_refused_at_start` (`0.0.0.0`, `[::]`, `192.0.2.10`, `localhost`) | Passed |
| This machine only, while running | `a_request_from_another_address_of_this_machine_cannot_connect` (this machine's own network address is refused) | Passed |
| Missing settings | `serve_without_its_settings_says_which_is_missing` | Passed |
| KER-011 | `ker_011_many_callers_at_once_get_numbers_without_gaps`: 24 callers at once over HTTP; the events are numbered 1 to 24 without a gap, each linked to the one before | Passed |

## Run it again

```
. .dev/local.env && scripts/dev-db up
scripts/capped cargo test -p ledgerd
verification/M1/T6-service-mutations.sh
scripts/check
```

## Red and green

| Evidence | What it shows |
|---|---|
| `evidence/T6-service.red.log` (28 Nov, 04:36 UTC) | The eight tests before the code: all fail, there is no `serve` |
| `evidence/T6-service.green.log` | All pass: `serve` 9, `migrate` 3 |
| `evidence/T6-check.green.log` | The whole check: 145 Rust tests, the crate graph (5 crates, 5 edges, all allowed), 43 guardrail tests, 32 tool tests, the secret scan, the evidence audit |

## The tests were tested

| Evidence | What it shows |
|---|---|
| `evidence/T6-service-mutation.red.log` (28 Nov, 05:15 UTC) | Twelve breaks, twelve caught: an address beyond this machine accepted; listening on every address; signing in as the owner of the schema; health without the database; no envelope for an unknown path; none for a wrong method; no clean stop; a dry run that commits; a preview that needs a key; invalid input answered 200; a refusal answered as invalid input; a conflict answered as a refusal |

## What self-verification found

- **Green at the first build, so the tests had to prove themselves.** They did: all twelve breaks were caught on the
  first run.
- **One case the tests had not sent.** Section 6 asks for the key only on a commit, but no test sent a preview without
  one. A test was added first, and one of the breaks (a preview that needs a key) is aimed at it.
- **A promise kept late.** The report of task 5 left many callers at once (KER-011) to this task. The test was
  added here, and checked by hand against the fault it is for: with the database's writer lock removed from
  `kernel.append_event`, three runs of three failed (callers collided on the same number); with the lock back, it
  passes. This break is not in the script, which changes only `serve.rs`; the twelve scripted breaks ran before the
  test was added and are unaffected by it.
- **A listening address is read as an IP address, not a name.** `localhost` is refused: a name is resolved by the
  system and could point anywhere, so it is not proof of this machine.

## Not covered

- Load beyond 24 callers, and timing: no performance figures are claimed in M1.
- Authentication and TLS: M3, with their own decision.
- The command line `tql`: task 7.

## Screenshots

| Image | What it shows |
|---|---|
| `evidence/T6-service.red.png`, `evidence/T6-service.green.png` | The tests failing before the code, then passing |
| `evidence/T6-service-mutation.red.png` | The twelve breaks, each caught by name |
| `evidence/T6-check.green.png` | The whole check, all passed |
