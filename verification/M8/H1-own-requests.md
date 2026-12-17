# Verification report: M8, H1: a person, and their agent, may read the requests they made

| | |
|---|---|
| Milestone | M8 |
| Task | H1: `approval.get` answers a request's proposer and the person its agent acted for |
| Cases | GAT-029 (`docs/design/test-cases/phase-0-foundation.md`); design `docs/design/m4-gate-tql.md`, 6.2 "Reading one's own request" and 6.5 |
| Date | 17 December 2026 |
| Verdict | Passed. Red 7 of 10 GAT-029 tests and 4 tests of `ledgerd` fail for want of the change; green 62 of 62; 10 breaks of 10 caught; the whole `scripts/check` passed (1082 cargo tests, 68 tool tests) |

## Why

An agent's command held by a rule waits for a person. The agent's person often holds no `approval` right (a clerk),
so `approval.get` answered `forbidden` to both, and the agent could not tell "approved" or "refused" from "still
waiting". It could then send the held command again under a new key, which makes a second request.

## What was built

- **The gate (`crates/ledger-gate/src/lib.rs`):**
  - `read_as`: when `authorize` answers `forbidden`, the read's own `own` check is asked. If it says yes, the read
    runs; if no, the same refusal as before (`forbidden`, `access.not-permitted`). Any other error passes through
    unchanged. A read without an `own` check (every other read) answers `false`, so nothing else changes.
  - `made_request`: true for the agent that proposed the request, acting for the same person as it did then, and for
    the person it acted for. A person's own request (no agent) is the person's only. A request that does not exist
    answers `false`, so a stranger learns nothing about whether it exists.
  - `request()` now also answers `event`: the `seq`, `command` and `key` of the event that decided the request, or
    `null` while it waits (left join on `p.decided_event_id`).
  - `REGISTRY_VERSION` `m7.20` → `m8.1` (the description changed); its digest is written in
    `crates/ledger-gate/tests/registry_version.rs`.
- **The read (`crates/ledger-gate/src/handlers/approvals.rs`, `handlers/mod.rs`):** `approval.get` is now a
  `GetRequest` with its `own` check; `ReadHandler::own` defaults to `false`. Its description ends "whoever made the
  request may read it, and the person their agent made it for", so `tql describe approval.get` and the MCP tool say
  so.
- **Approving and refusing:** unchanged. Reading gives no right to decide (tested).
- **The skill (`agent/ledger/SKILL.md`):** after the `tql approval get` block, a paragraph telling the agent to read
  how its request ended and never to send a held command again with a new key.
- **The skill's word limit: 900 → 950** (`crates/ledgerd/tests/agent_skill.rs`, `docs/design/m7-shared-services.md`).
  The body is 944 words, up from 896. The reason: the own-request paragraph stops a duplicate request, and a
  duplicate costs more than 44 words of context.

## What it must do

| Promise | Test | Result |
|---|---|---|
| While it waits, its proposer (the agent) and its person read it: `pending`, no event | `own_requests::gat_029_while_it_waits_its_proposer_and_its_person_read_it` | Passed |
| Once approved, they read `committed`, who decided, and the event it made | `own_requests::gat_029_once_approved_they_read_who_decided_and_the_event_it_made` | Passed |
| Once rejected, they read `rejected` and why | `own_requests::gat_029_once_rejected_they_read_why` | Passed |
| Approved but no longer valid: they read `refused` | `own_requests::gat_029_approved_but_no_longer_valid_they_read_that_it_was_refused` | Passed |
| Once expired, they read `expired` | `own_requests::gat_029_once_expired_they_read_that` | Passed |
| A person's own request is the person's, not their agent's | `own_requests::gat_029_a_person_s_own_request_is_the_person_s_not_their_agent_s` | Passed |
| Anyone else, and an unknown number, get the same words: `forbidden`, `access.not-permitted` | `own_requests::gat_029_no_one_else_reads_it_nor_learns_whether_it_exists` | Passed |
| Holders of the approval right read every request as before | `own_requests::gat_029_the_approval_right_reads_every_request_as_before` | Passed |
| To read it is not to decide it | `own_requests::gat_029_to_read_it_is_not_to_decide_it` | Passed |
| `describe` says who may read it | `own_requests::gat_029_describe_says_who_may_read_it` | Passed |
| Through the service: an agent reads how the request it made ended | `agent_path::an_agent_reads_how_the_request_it_made_ended` | Passed |
| Through MCP: the agent reads its request pending, then committed; the tool's description says who may read | `mcp::a_refusal_a_hold_and_a_forbidden_command_are_results_marked_as_errors`, `mcp::every_command_and_read_is_a_tool_made_from_the_business_as_it_stands` | Passed |
| The skill tells the agent to read its own request, never to send it again under a new key; it fits 950 words | `agent_skill::the_rules_of_the_architecture_are_there`, `agent_skill::the_skill_has_its_front_matter_and_fits_its_budget` | Passed |
| The registry's version moves with its commands | `registry_version::the_registry_s_version_changes_with_its_commands` | Passed |

## Run it again

```
. .dev/local.env && scripts/dev-db up
scripts/capped cargo build -p ledgerd -p tql
scripts/capped cargo test -p ledger-gate --test own_requests --test registry_version --test approvals
scripts/capped cargo test -p ledgerd --test agent_path --test mcp --test agent_skill --test approval_page
verification/M8/H1-own-requests-mutations.sh
scripts/check
```

## Red and green

| Evidence | What it shows |
|---|---|
| `evidence/H1-own-requests.red.log` | Before the change, the new tests: GAT-029 7 of 10 fail, each on `forbidden` or the old description. The 3 that pass guard what must not change (others refused, the approval right, reading is not deciding). In `ledgerd`, the 4 new or changed checks fail (the agent refused, the skill's paragraph missing, the tool's old description); the rest pass |
| `evidence/H1-own-requests.green.log` | After: 62 of 62, with the gate's approval tests and the approval page |
| `evidence/H1-workspace.green.log` | The whole `scripts/check`: all passed, 1082 cargo tests and 68 tool tests, the break anchors, the secret scan and the evidence audit |
| `evidence/H1-own-requests-mutations.red.log` | Ten breaks, ten caught (the first run) |

## The tests were tested

Ten breaks in `H1-own-requests-mutations.sh`, each caught (the first run):
- no one may read the request they made;
- anyone may read any request;
- the agent that proposed it may not read it;
- the person it was made for may not read it;
- an agent acting for someone else still reads it;
- any agent of the person reads it;
- an agent reads what its person proposed directly;
- a request that does not exist is told apart from another's;
- the event named is not the one that decided it;
- the description does not say who may read it.

`scripts/check-break-anchors`: 1625 anchors, each found on exactly one line.

## Open

- `approval.get` does not apply units or reach: a holder of the approval right in one unit reads another unit's
  requests. This was already the case before this change and is unchanged by it; a follow-up.
- A request past its time reads `pending` until the job closes it (as before).
