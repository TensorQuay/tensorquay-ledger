# Verification report: M7, task 9f, part 1: `business.describe` and `may_run`

| | |
|---|---|
| Milestone | M7 Shared services |
| Task | T9f, part 1, of `docs/design/m7-shared-services.md` ("Task 9f in detail: what the first scored runs taught") |
| Cases | SET-024 |
| Date | 13 December 2026 |
| Verdict | **Passed.** SET-024 through the gate, and `business.describe` through the running service by `tql` and by MCP with the same answer; `may_run`'s five units; 12 of 12 breaks caught; no earlier break script needed again (this part changes no line an earlier break plants on); the workspace from a clean build: 1026 passed, 0 failed, 1 ignored; `scripts/check`: all passed (1038 tests) |

## What was built

- **`ledger_control::may_run(holdings, now, principal, asked)`**: for each command or read asked (its name and group,
  in the order given), `authorize_on` with no inputs; where that refuses, again with each matching permission's own
  allowed inputs (a word or words separated by commas taken as a list), and listed with them as `only`. Allowed only
  to propose: `propose`. An agent's answer is its own and its person's together, as `authorize_on` already makes it.
  A pure function over what the principal holds; `ledger-control` gains no dependency (the gate makes the JSON).
- **`business.describe`** (`ledger-gate`, `describe.rs`; group `master-data-read`; registered last, registry
  `m7.20`; no migration), one answer:
  - `business`: its name and time zone (`status.get`'s);
  - `units`: the organisation tree (`unit.list`'s);
  - `accounts`: `quantity`, `money` and `boundary`, each with code, name, unit and currency (`account.list`'s, in the
    caller's session: within sight, the empty ones too);
  - `items`: the first 50 by code, each with its name and its open SKUs; `more_items` past 50 (`{count, read}`), else
    null. Read with a limit of its own: `record.list` refuses past the export row limit, which an orientation read
    must not;
  - `held_by`: the live rules whose effect is `approval` (code, what they apply to, unit, words);
  - `may`: `may_run` over every command and read, but the job's and the installer's own commands for anyone else.
- **`tql business describe`** and the MCP tool **`business_describe`** come from the registry, as every read's do.

## What it must do

| Case | Test | Result |
|---|---|---|
| SET-024, staff at Bugis: the accounts within sight by kind, the empty customers' boundary among them, not the warehouse's; SHOE with its open SKU, not its closed one; only the rule that holds; `party.add` with `only` customers; no posting (the starter staff role has none) and none of the owner's set-up | `set_024_business_describe_says_what_there_is_and_what_the_caller_may_do` (through the gate) | Passed |
| SET-024: the accountant sees both units' locations; the owner may set rules and grant roles, never the job's or the installer's commands; 51 items give 50, by code, and `more_items` 51 with the read; an actor with no grant is refused | the same test | Passed |
| An agent: what it and its person may both do (the agent may post, its staff person may not: not listed); its person's sight | `an_agent_s_describe_is_what_it_and_its_person_may_both_do` | Passed |
| `may_run`: a plain grant in the registry's order; a permission with conditions listed with its inputs (a list, and words with commas); propose only; nothing granted, and a grant not yet live; an agent and its person | the five `may_run` units of `ledger-control` | Passed |
| Through the running service: `tql business describe` is answered by the service; MCP lists `business_describe` and its answer equals `tql`'s | `tql_and_mcp_reach_business_describe_and_give_the_same_answer` | Passed |

## Run it again

```
. .dev/local.env && scripts/dev-db up
scripts/capped cargo test -p ledger-control --lib may_run
scripts/capped cargo test -p ledger-gate --test business_describe --test registry_version --test handlers --test describe
scripts/capped cargo build -p ledgerd -p tql
scripts/capped cargo test -p ledgerd --test business_describe --test mcp
CARGO_INCREMENTAL=0 timeout 7200 verification/M7/T9f-describe-mutations.sh
scripts/check
```

## Red and green

| Evidence | What it shows |
|---|---|
| `evidence/T9f-may-run.red.log` | `may_run` a `todo!()`: its 5 units fail, "not yet implemented: may_run" |
| `evidence/T9f-may-run.green.log` | After: `ledger-control`'s units, 34 of 34 |
| `evidence/T9f-describe.red.log` | The gate before the read: its 2 tests fail, "there is no read business.describe" (the whole set-up ran first) |
| `evidence/T9f-describe.green.log` | After: the describe, registry, handlers and `tql describe` tests, and `may_run`'s units |
| `evidence/T9f-describe-service.green.log` | Through the running service, `tql` and MCP, and MCP's own tests, 9 of 9 (written after the read: the breaks show it bites) |
| `evidence/T9f-part1.green.log` | The workspace from a clean build: 1026 passed, 0 failed, 1 ignored (the real model runs) |
| `evidence/T9f-describe-mutations.red.log` | 12 planted bugs, 12 caught (exit 1 = every break caught) |

## The tests were tested

`verification/M7/T9f-describe-mutations.sh` plants 12 bugs, one at a time, and runs `may_run`'s units, the gate's
tests and the test through the service against each. **12 of 12 were caught**.

| Area | Breaks |
|---|---|
| `may_run` | lists what the caller may not use; does not ask again with a permission's inputs; calls a propose-only command runnable; takes a permission's words as one word |
| `business.describe` | reads as the owner, not in the caller's session; lists a closed SKU; gives items without their SKUs; lists past fifty items; says nothing of the items past fifty; lists a rule that only warns; lists the job's and the installer's commands; not registered |

**No earlier script was run again:** this part adds a function, a module, a read and its registration, and changes
no line an earlier break plants on (the only changed lines are `REGISTRY_VERSION` and the read list; no script has a
break on either). `scripts/check-break-anchors`: 1557 anchors, each found on exactly one line.

## What self-verification found

- **The test was wrong that staff may post.** The starter staff role (migrations 0014, 0020, 0021) holds
  `master-data-read`, `party.add` for customers and `self`: no journal permission. The read said so; the test now
  does too, and checks that staff are not told they may post (the design's case never said they may; the 11 December
  draft did).
- **An item's name lives in its current version** (`kernel.item_version`), not on `kernel.item`: the first query
  failed in the database ("column i.name does not exist").
- **The gate already had a method `describe`** (`tql describe`'s); the new one is `business_described`.
- **An agent's grant needs a unit:** the back-office agent's permissions are scoped to units, so a grant without one
  reaches nothing; the test grants it at ROOT, as the evaluation does.
- **`record.list` would refuse a large business:** it stops past `LEDGER_EXPORT_MAX_ROWS`. The orientation read has a
  limit of its own (50, then a count).
- **The first test file was written over an existing one** (`crates/ledger-gate/tests/describe.rs`, M4's `tql
  describe` tests); restored from git at once, before any run, and the new tests have their own file.
- **`unit.list` is the whole tree, not only the units within sight** (it always was); `describe` gives what
  `unit.list` gives. The design said "within sight"; corrected there.

## Not covered

- **Part 2:** the skill, the runner's steps, AGT-012 and AGT-013.
- **Task 9e's second run**, which measures this against the first, waits for a GPU slot and the founder's key.
