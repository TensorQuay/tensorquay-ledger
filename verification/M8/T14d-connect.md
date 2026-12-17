# Verification report: M8, task T14d, part 1: "Connect my agent"

| | |
|---|---|
| Milestone | M8 Shop track: version 1 |
| Task | T14d of `docs/design/m8-shop-track.md`, part 1: a person makes a key for their own agent on the page at `/connect`, shown once. Part 2 (the owner bound at install from their Agent account) waits for the Agent's admin API |
| Design | Section 15 of `docs/design/m8-shop-track.md`; decision 0019, point 8; cases CON-001 to CON-003 (`docs/design/test-cases/phase-1-first-shop.md`, section 8) |
| Date | 17 December 2026 |
| Verdict | **Passed.** Red first: the three new tests fail for want of the feature. Green, on the base with tasks H1 and H2: `approval_page` 23 of 23 and the registry's version paired with its digest (`m8.2`). 9 breaks of 9 caught. The whole check passes. Three green runs failed before it: one fault in the code (the business read by a function the service may not call) and two in the tests; the first commit's whole check found the new command out of its place in the catalogue; each is under Findings |

## What was built

- **`credential.connect`** (`crates/ledger-gate/src/handlers/access.rs`), in the group `self`: the asker must be a
  person, and the agent named, or the only one, an active agent that works for them; otherwise refused,
  `credential.connect-own`, exit 5 (exit 4 when no agent works for them, or several do and none is named). It then
  makes a key for that agent as `credential.issue` does: the secret made in the handler, kept as its digest, shown once
  in the reply of the commit, never in the event.
- **The page at `/connect`** (`crates/ledgerd/src/page.rs`): the sign-in form; signed in, the person's agents and one
  button. The session's scope is `connect` (`ledger_gate::CONNECT`), never a request's number, so a request's session
  opens nothing here and this session decides no request. The cookie's path is `/connect`, 10 minutes,
  `HttpOnly; Secure; SameSite=Strict`.
- **`POST /connect/key`**: a form from another site, or without the session's own form token, makes nothing (403); the
  gate runs `credential.connect` as the session's person (`Gate::connect_on_page`), naming the only agent when none is
  chosen, so the record names it; each press under a key of its own, so each press makes a new key.
- **The registry's version** moves to `m8.2`; no migration.

## What it must do

| Case | Test | Result |
|---|---|---|
| CON-001: a person makes a key for their own agent, shown once; the event names the person and the agent, never the key; a second press makes a second key | `a_person_makes_a_key_for_their_own_agent_shown_once` | passes |
| CON-002: only a person makes a key, only for their own agent; no role, no agent, another's agent: nothing made | `only_a_person_makes_a_key_and_only_for_their_own_agent` | passes |
| CON-003: a connect sign-in serves the connect page only; wrong code, request session, no or another session's form token, another site: nothing made | `a_connect_sign_in_serves_the_connect_page_only` | passes |

**Red first** (`evidence/T14d-red.log`): with the new code taken out, the three fail for want of it: `POST /connect`
answers 404 ("there is nothing at POST /connect") where the sign-in expects 303 and 401; `tql credential connect` exits 4,
"there is no command", where the refusal is 5. A first red run failed for want of the `tql` binary in a fresh build
folder, not of the feature; it is kept (`evidence/T14d-red-no-tql.log`) and was not counted.

**Green** (`evidence/T14d-green.log`): `approval_page` 23 of 23, the three new tests and the 20 before them (task H2, merged first, added one). Every test of the workspace passed in the same tree, run without stopping at a failure. Three green
runs before it failed; see Findings.

## Breaks (`verification/M8/T14d-connect-mutations.sh`: 9 of 9 caught, exit 1; the files are back to the code as committed after the run)

Run on the base with task H1, before the command moved to the catalogue's end and before the rebase onto task H2. Neither
change touches a line these breaks change; the anchor check, in the whole check at the commit, finds each of them.

| Break | Result |
|---|---|
| an agent makes a key (the asker's kind is not looked at) | caught (1 test) |
| a person makes a key for any agent, another person's too | caught (1) |
| the key is made for the person, not for their agent | caught (2) |
| the page takes another session's form token | caught (1) |
| every press sends the same key, so the second makes no new key | caught (1) |
| a connect sign-in opens a request's page | caught (3) |
| a request's session opens the connect page | caught (3) |
| the connect cookie goes to every path of the ledger | caught (3) |
| a key form from another site is taken | caught (1) |

## The whole check

`scripts/check`: passed, through the commit's own hook (tests, lint, break anchors, secrets, evidence).

**The registry:** `REGISTRY_VERSION` is `m8.2`, after task H1's `m8.1`, with its digest written in
`crates/ledger-gate/tests/registry_version.rs` after the rebase.

## Findings

- **Found by the first green run:** the new command and the page's list of agents asked the database for
  `foundation.current_business()`, which the service's role may not call (by design: the schema's own test proves the
  service cannot call a function it was not given). Every connect answered 500, "the record could not be read or
  written". The query text is not checked at build time, so only a run shows it. Both queries now take the business
  from the command's step (`$1::uuid`), as every other handler does. The failed run is kept
  (`evidence/T14d-green-1-current-business.log`).
- **Found by the next green runs, both in the test, not the code:**
  - CON-002 counted the credentials before the test wrote the agent's own test key, so "nothing made by the agent"
    was off by one (`evidence/T14d-green-2-count.log`). The count now follows that key.
  - CON-002's person with no agent (Kim) has a page with no form, rightly; the test then sent an empty form token, so
    the press "with no role" was refused for its form (403), not by the gate (also 403): it passed for the wrong
    reason, and the press "with no agent" failed (`evidence/T14d-green-3-kim-form.log`). The test now sends the
    session's own token, as a post made by hand would, and checks the refusal is not the form's.
- **Found by the whole check at the first commit:** `credential.connect` was placed in the catalogue beside
  `credential.issue`, before `credential.revoke`. The contract test of M3 (`crates/ledger-gate/tests/handlers.rs`)
  keeps every older command in its place, with new ones after them; it failed. The command now comes last in the
  catalogue, and the registry's digest was written again for that order. The second commit's check then stopped on
  `the_registry_is_served` (`crates/ledgerd/tests/serve.rs`), which names every served command in its order: the new
  command was not in it. It is now, last. Because the test runner stops at the first failing test file, every test of
  the workspace was then run without stopping, to find any other such list at once.
- Found while writing the tests, by reading: a person with no role cannot connect an agent, because `self` comes with a
  role (Kim, in CON-002, is given `staff` first); an agent with no role cannot use its key for `actor.me` either (Kim's
  agent is given `assistant-agent`). Both are the access model working as designed, not faults.
- Found while writing the breaks: two lines of the new code repeated the text of older breaks' anchors (`credential.issue`'s
  shown-once line; the page's form check); written differently, so every anchor is again on exactly one line.
- The agent's skill does not mention `/connect` yet: a line for it ("if you have no key, ask your person to open
  `/connect` and paste the key into your settings; never ask for it in the chat") follows in its own change, now that task H1's skill change is
  merged, within the skill's word budget.

## Logs

Under `verification/M8/evidence/`, each listed in `MANIFEST.sha256`:

- `T14d-red.log`: the red run (`T14d-red-no-tql.log`: the first, not counted).
- `T14d-green.log`: the green run on the base with H1; `T14d-green-1-current-business.log`, `T14d-green-2-count.log`,
  `T14d-green-3-kim-form.log`: the three failed runs of Findings; `T14d-green-4-before-rebase.log`: the first green
  run, before the rebase; `T14d-green-5-catalogue-order.log`: green before the command moved to the catalogue's end.
- `T14d-connect-mutations.log`: the breaks.
