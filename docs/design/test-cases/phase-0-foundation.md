# Phase 0, Foundation: Test Cases

| | |
|---|---|
| Status | v1.0 for the build. Cases are written as files before the code they prove |
| Date | 24 November 2026 |
| Covers | Work packages P0-01 to P0-15, milestones M0 to M6 |
| Reads with | `../phase-0-foundation.md` (the design), `../DEV-PLAN.md` (the order), `../../VERIFICATION.md` (the method), `../../DEV-RULES.md` (the rules) |

This is the full list of what must be true before the foundation is called done: 233 cases. The short catalogue in
`VERIFICATION.md`, section 12, is a summary of this document; where they differ, this document governs.

## 1. How to read a case

| Column | Meaning |
|---|---|
| Id | An area and three digits. Never reused. A gap in the numbers is deliberate: it leaves room in the milestone before |
| Given | The state before, in the fixtures of section 2 unless said otherwise |
| When | What is done. `tql ...` means through the command line; "SQL" means straight to the database; "unit" means a function called in a test |
| Then | What the reply and the record must show. An exit code is that of `tql` |
| L | Level of proof: 0 a unit or module test, 1 an invariant or a bypass attempt, 2 a case or scenario through `tql` |
| T | Type: P the normal path, N a refusal, B a boundary, C two callers at once, F a failure, S an attack |

Exit codes: 0 done, 1 unexpected error, 2 refused by a rule, 3 waiting for approval, 4 invalid input, 5 not permitted,
6 conflict.

Every case of level 2 also checks, without saying so each time: the reply has the envelope (`ok`, `type`,
`schema_version`, `correlation_id`); exactly one event was written for a commit and none for anything else; and the
balances equal the sum of the entry lines.

## 2. Fixtures

Two small worlds, built by the simulator from a seed. Names here are used in the cases.

### 2.1 The shop world (`shop-tiny`, seed 7)

| Kind | Fixture |
|---|---|
| Units | `ROOT`; `RETAIL` under it; `SHOP-BUGIS` under `RETAIL`; `WHOLESALE` under `ROOT` |
| Quantity accounts (locations) | `LOC-BUGIS` in `SHOP-BUGIS`; `LOC-WH` in `WHOLESALE`. Neither may go below zero |
| Boundary accounts | `BND-SUPPLIERS`, `BND-CUSTOMERS`, `BND-ADJUST`. These may go below zero |
| Money accounts (SGD) | `CASH`, `SALES`, `INVENTORY`, `COGS`, `RECEIVABLE` |
| Items | `SHOE`, kind good, with variants `SHOE-38-BLK` and `SHOE-39-BLK` |
| Opening stock | 5 of `SHOE-38-BLK` and 3 of `SHOE-39-BLK` at `LOC-BUGIS` |
| Parties | `P-ALICE` customer, with a phone number (personal); `P-SUPPLY` supplier; `P-MEI` employee |
| Actors | `owner` Owner; `mgr` Manager at `RETAIL`; `staff` Staff at `SHOP-BUGIS`; `acct` Accountant; `agent-a` Assistant agent for `staff`; `agent-b` Back-office agent for `mgr`; `jobs` the job actor |
| Dimensions | `channel` with values `shop`, `online`; `project` with `POPUP-DEC`, valid 1 to 31 December 2026 |
| Rules | `journal.limit`: a money journal by a Manager over SGD 500.00 needs approval (business layer). `entry.future`: an effective time more than one day ahead is refused (module layer) |
| Limits | `mgr`: at most SGD 2,000.00 for one journal, at most 10 journals a day |
| Custom fields | `season` on items (choice: `SS26`, `AW26`), class public; `cost_note` on items, class cost |
| Time | Singapore time (8 hours ahead of Greenwich). The first day is 1 December 2026, a Tuesday. A pair sells for SGD 60.00 |
| Day 1 | Worked by hand, the same for every seed: the day of SIM-003. From day 2 the seed decides: sales for cash and on `P-ALICE`'s account, her payments, deliveries, moves from the warehouse; each week a delivery to the warehouse and a count of the shelf |
| Planted cases | One every third day, in turn: `oversell` (one pair more than there is: refused by `account.no-negative`), `unbalanced` (refused by `entry.balances`), `last-unit` (exactly what is on the shelf leaves: recorded) |

### 2.2 The goods-free world (`office-tiny`, seed 7)

No item of kind good. It proves the core knows no trade.

| Kind | Fixture |
|---|---|
| Units | `ROOT`; `OFFICE` under it |
| Items | `LEAVE-DAY` kind day; `HOUR` kind hour |
| Quantity accounts | `LEAVE-ANNUAL`, `HOURS`. `LEAVE-ANNUAL` may not go below zero for an employee |
| Boundary accounts | `BND-ENTITLEMENT`, `BND-WORK` |
| Parties | `P-MEI` employee, grade `G2`, joined 15 March 2025; `P-RAJ` employee, grade `G3`, joined 1 June 2020 |
| Rate table | `leave.days`: `G2` 14, `G3` 16, from 1 January 2026; plus 1 for each full year of service, at most 18 |
| Calculations | `leave.entitlement` reads grade and join date and the table; policy adjust. `sample.keep` with policy keep; `sample.flag` with policy flag |
| Time | Singapore time. The first day is 4 January 2027, a Monday. Nothing happens at a weekend |
| Day 1 | Worked by hand, the same for every seed: the leave of 2027 is credited, 15 days to `P-MEI` (14, and one full year) and 18 to `P-RAJ` (16 and six full years is 22, but at most 18). From day 2 the seed decides: leave taken by the day or the half day, and hours by the half hour |
| Planted cases | One every third day, or on the next working day, in turn: `overdraw` (one day more than is left: refused by `account.no-negative`), `unbalanced` (eight hours out and seven in: refused by `entry.balances`) |

## 3. Cases of M0, Ground

### 3.1 Build and guardrails (P0-01). All verified on 24 November 2026

| Id | Case | Given | When | Then | L | T |
|---|---|---|---|---|---|---|
| BLD-001 | The check passes on a clean tree | A clean checkout | `scripts/check` | Format, lint, tests, guardrail tests and the evidence audit all pass | 0 | P |
| BLD-002 | No commit on a failing check | A staged change; the check fails | A commit | Refused, saying the check failed | 0 | N |
| BLD-003 | Code needs its report | A staged change to code | A commit with no `Verified-by:` line; then one naming a missing report; then one naming a real report | Refused; refused; accepted | 0 | N |
| BLD-004 | No attribution, no private path | A staged change, in a clone and in a worktree | A commit with an attribution line; a loose first line; a file holding a private path; a file or a message holding a name on the local list of private names (kept in the repository's common folder) | Each refused, saying why | 0 | N |
| BLD-005 | Evidence is real | Evidence files and a manifest | The audit after a file is changed, is left out of the manifest, or is not tracked | Fails each time and names the file | 0 | N |
| BLD-006 | Builds are capped | The capped wrapper with limits set | A command run through it | It runs with those limits on memory and parallel jobs | 0 | P |
| BLD-007 | A run is captured whole | A command | `scripts/verify ... green` and `... red` | The whole output and the exit code are kept; no private path; an image; every file hashed; a "red" run that passes is an error | 0 | P |
| BLD-009 | No secret can be committed | A staged file with a private key, a cloud key id, a hosting token, a password or key written out in small letters or in capitals, a password inside an address; a file named as an environment or key file; and an old commit that held a token | A commit; the scan of the tree; the scan of the history | Each commit is refused, naming the file and line and never the secret. Words about secrets and a placeholder are accepted. The history scan finds the old token though the tree is clean | 0 | S |
| BLD-010 | The project's identity | In a maintainer's clone (`git config ledger.maintainer true`): a commit made under another name or address; a history with one such commit. Outside one: a contributor's commit under their own name | The commit; the check before publishing | In a maintainer's clone the commit is refused, saying which identity is expected; outside one it is accepted. The check before publishing fails and counts the commits by another identity that their author did not sign off | 0 | N |
| BLD-011 | The development database | Docker; no settings file yet | `scripts/dev-db up`, `status`, `down`; a connection from this machine as each role; a wrong password | It listens on this machine only; each of the three roles has its own long password, made here and never shown, in a file only its owner can read and git ignores; every role is asked for its password; the service role has no special rights; `up` twice changes nothing; `down` keeps the settings | 0 | S |
| BLD-008 | Evidence tells the truth | A log named green that records a failure; one named red that records a pass | The audit | Fails and names the file. A report may name the run being captured | 0 | N |
| BLD-012 | Every break can still be run | Break scripts whose text to break is gone, or on two lines; files named through variables; breaks over three lines; the older form without a file | `scripts/check-break-anchors`, alone and in the whole check | Each such break is named with its script, and the check fails; breaks as written pass | 0 | N |
| BLD-018 | Every commit is signed off by its author | A commit with no sign-off; with someone else's; with the author's own; a range of commits, one unsigned or signed off by someone else; a contributor's signed-off commit in the history | The commit; `scripts/check-signoff <range>`; the check before publishing | The first two refused, the third accepted (the Developer Certificate of Origin, `DCO`); the range refused, naming the commit, and a signed range passes; the check before publishing accepts the contributor's commit and address, and still refuses an unsigned one | 0 | N |
| BLD-020 | A break whose broken code does not build is never counted as caught | A break script without the rule; with a failed build written as a failed test; with a build nobody looks at; with a last look that passes code that does not build; one that builds nothing | `scripts/check-break-anchors`, alone and in the whole check | Each is named with what it lacks, and the whole check fails; the last is accepted | 0 | N |
| BLD-021 | The README's first steps run as they are printed | A folder with nothing in `.dev`; a free port in place of the printed one | The lines under "Trying it", taken from the README and run in one go | Every step answers, and the balance list says S$40.00 in CASH | 0 | P |
| BLD-023 | A break on a migration changes what runs, for a trigger, an index and a constraint too | A break on a trigger, an index, a named and an unnamed constraint that a later migration drops; on each in force; on one only spoken of in a comment | `scripts/check-break-anchors`, alone and in the whole check | The first four are named with both files, and the whole check fails; the others are accepted | 0 | N |
| BLD-024 | A break on Rust code changes the program, not its tests | A break on a line of a test module, of a helper and of an import behind `#[cfg(test)]`; on lines before, between and after such items | `scripts/check-break-anchors`, alone and in the whole check | The first three are named with their file, and the whole check fails; the others are accepted | 0 | N |
| BLD-025 | A release needs the end-to-end run | A scratch repository with every public file and a stand-in for the run: one that holds, one that doesn't | `scripts/release-gate`; `scripts/release-gate --no-install` | It passes with the run that holds, `--from` the oldest public version; it refuses, naming the run, when it doesn't; without the run its last line says that it was left out | 0 | P |
| BLD-026 | The guard tests leave nothing behind | An empty folder as the temporary one | The guard tests, once to their end and once stopped after a second | The folder is empty both times; it was not while they ran | 0 | N |
| BLD-027 | A break caught before is run again by the tests that saw it, and never called missed by them alone | A scratch repository with a stand-in for `cargo` and four breaks: one its test still sees, one whose test was renamed, one its test sees no more, one nobody sees; a stop half-way, and one pressed three times; two breaks of the same words; one whose words a loop makes; a test that fails on the sources as they are | `scripts/break-again <break script> [<words>...]` | The first is caught by one test of the newest record; the second and third by every test; the fourth is missed; the build is as it was; after the stops no break is left; the two of the same words are refused, the loop's is said as not run; the last is said | 0 | N |
| BLD-028 | A test that makes a repository of its own leaves that of the commit it runs in alone | Every test script that runs `git init`, called with a commit's `GIT_DIR` and `GIT_INDEX_FILE` | `scripts/tests/guard_test.sh`; `scripts/check` | The commit's index is as it was; the script takes the two out of its environment | 0 | N |
| BLD-029 | A break script builds the test programs it runs, no others | A break script that builds with `cargo build --tests`; one that runs whole crates without naming a test program; one that names only words; one that says them all by a variable's default, without a crate, by `--all`, by a star, by `--package=`; two that name their programs | `scripts/check-break-anchors`, alone and in the whole check | All but the last are refused, each by the script's name | 0 | T |
| BLD-030 | A pack that is in main never changes | A scratch repository with a pack in main; the pack changed, committed and not; gone; a version that isn't in main yet, and a pack for tests, changed; an old main beside a newer one; no main at all | `scripts/check-packs` refuses what changed or went, naming the file and saying that a change is a new version; the other two pass; the newest main counts; without a main it says that it needs one |
| BLD-031 | A break on a pack changes a version that its tests read | Break scripts on version 1.2 of a pack whose tests name 1.5, alone and beside a program that names none; on 1.5 where they name 1.10; on the version they name, on an older one they name too, on a newer one; tests that name none; a pack whose name only ends alike | `scripts/check-break-anchors`, alone and in the whole check | The first three are refused, naming the break and the version that is read; the others are accepted | 0 | T |
| BLD-032 | PostgreSQL takes every broken text of a break on a migration | Breaks whose text is refused, alone and among others; one that leaves a quote open; one of two places; one that makes something; one of a later migration, and one that uses what only a later one makes; a module's; a migration that is itself refused; no database | `scripts/check-broken-sql`, alone and in the whole check | Each refused text is named with its list, its break and PostgreSQL's words; the others are taken; a text is tried at its migration's place and taken back; nothing is left behind; without a database it fails | 1 | T |

### 3.2 Cases and runner (P0-02)

The case file format has 14 unit tests of its own, listed in its verification report. The runner:

| Id | Case | Given | When | Then | L | T |
|---|---|---|---|---|---|---|
| RUN-001 | A true case passes | A case that expects exit 0; a stand-in command line that returns it | The runner | Pass | 0 | P |
| RUN-002 | A false case fails clearly | A case that expects exit 2; the stand-in returns 0 | The runner | Fail, showing expected 2 and actual 0, and the reply | 0 | N |
| RUN-003 | The report | Five cases, two failing, covering three requirements | The runner | A report by case and by requirement id: passed, failed, and which requirement each failure touches | 0 | P |
| RUN-004 | A missing program is not a pass | The command-line program does not exist | The runner | Every case is an error, not a pass; the exit code is not 0 | 0 | F |
| RUN-005 | A step that hangs | The stand-in never returns | The runner with a time limit | That case fails with "timed out"; the others still run | 0 | F |
| RUN-006 | A reply that is not a reply | The stand-in prints text that is not the envelope | The runner | Fail, naming the fault | 0 | N |
| RUN-007 | One failure does not hide the rest | Ten cases, the third fails | The runner | All ten run, in id order; the exit code is not 0 | 0 | P |
| RUN-008 | "Record unchanged" is checked | A case with `record = "unchanged"`; the stand-in secretly writes | The runner | Fail: the table hash differs before and after | 0 | N |
| RUN-009 | The same suite twice | A suite and a seed | The runner, twice | The same report, byte for byte apart from times | 0 | P |
| RUN-010 | A broken case file | One case file the format refuses | The runner | It is reported as a broken case, counted apart from passes and failures; the exit code is not 0 | 0 | N |

### 3.3 Simulator and answer key (P0-03). All but SIM-006 verified on 24 November 2026

SIM-006 compares the generated commands with the service's own contracts, so it waits for the command line (M4).

| Id | Case | Given | When | Then | L | T |
|---|---|---|---|---|---|---|
| SIM-001 | The same seed | Seed 7 | The generator, twice | The same commands and the same answer key | 0 | P |
| SIM-002 | Another seed | Seeds 7 and 8 | The generator | Different commands | 0 | P |
| SIM-003 | The answer key against hand-worked figures | `shop-tiny`; day 1: 2 of `SHOE-38-BLK` leave to customers for SGD 120.00 cash; 4 of `SHOE-39-BLK` arrive from the supplier | The answer key for the end of day 1 | `LOC-BUGIS` holds 3 and 7; `CASH` is +120.00; `BND-CUSTOMERS` +2; `BND-SUPPLIERS` −4 | 0 | P |
| SIM-004 | A world with no goods | `office-tiny` | The generator | People, days and hours only; no item of kind good; no location | 0 | P |
| SIM-005 | The simulator stands alone | The workspace | The crate graph | The simulator crate depends on no other crate of the workspace | 0 | P |
| SIM-006 | Generated commands are well formed | Either world | Every generated command against the service's contracts | Each is valid input | 2 | P |
| SIM-007 | The answer key checks itself | A world whose generator is made to emit an unbalanced movement | The answer key | It refuses the world; it never produces a key for it | 0 | N |
| SIM-008 | Day ends | A command at 23:59:59 and one at 00:00:00, business time | The answer key by day | They fall on different days | 0 | B |
| SIM-009 | Planted cases are known | A world with planted cases | The manifest | Each planted case is listed with its position and its right outcome | 0 | P |

## 4. Cases of M1 and M2: the kernel and the event history

### 4.1 Kernel (P0-04)

| Id | Case | Given | When | Then | L | T |
|---|---|---|---|---|---|---|
| KER-001 | A balanced quantity entry | `shop-tiny` | `tql journal post`: `LOC-BUGIS` −2 and `BND-CUSTOMERS` +2 of `SHOE-38-BLK` | Exit 0; `LOC-BUGIS` holds 3; no other balance moves | 2 | P |
| KER-002 | A balanced money entry | `shop-tiny` | `CASH` +120.00, `SALES` −120.00 | Exit 0; both balances move by exactly that | 2 | P |
| KER-003 | An unbalanced entry | `shop-tiny` | `LOC-BUGIS` −2, `BND-CUSTOMERS` +1 | Exit 2, rule `entry.balances`; record unchanged | 2 | N |
| KER-004 | A direct write | The service's database role | SQL: insert a row into an entry table | The database refuses it | 1 | S |
| KER-005 | Selling what is not there | 5 on hand | −6 of `SHOE-38-BLK` from `LOC-BUGIS` | Exit 2, rule `account.no-negative`, with facts: available 5, asked 6 | 2 | N |
| KER-006 | Balance is per currency | Accounts in SGD and USD | An entry balanced in SGD and not in USD | Exit 2, `entry.balances`, naming the currency | 2 | N |
| KER-007 | Balance is per item | `shop-tiny` | −2 of `SHOE-38-BLK` and +2 of `SHOE-39-BLK` | Exit 2, `entry.balances` | 2 | N |
| KER-008 | A boundary may go below zero | `BND-SUPPLIERS` at 0 | +4 into `LOC-BUGIS`, −4 from `BND-SUPPLIERS` | Exit 0; the boundary shows −4 | 2 | B |
| KER-009 | An account that does not exist | `shop-tiny` | A line on `LOC-NOWHERE` | Exit 4, naming the account | 2 | N |
| KER-010 | Versions | `P-ALICE` renamed on 2 December | `tql record get party P-ALICE --as-of` 1 December, then now | The old name; then the new one. One current version | 2 | P |
| KER-011 | Numbers without gaps | `shop-tiny` | 50 journals created at once | Numbers 1 to 50, each once | 1 | C |
| KER-012 | A status move not allowed | A posted journal | A move the workflow does not list | Exit 2; the status is unchanged | 2 | N |
| KER-013 | A hold | 5 on hand | `tql journal post --pending` for 2 | Available 3; posted still 5 | 2 | P |
| KER-014 | A hold resolved | A hold of 2 | `hold post` 1; a second hold voided; a third left past its time | Posted falls by 1 and the other 1 is released; the void releases all; the expiry releases all, as an event of the job actor | 2 | P |
| KER-015 | Two callers, one last item | 1 on hand | Two sales of 1 at the same moment | One exit 0; the other exit 2, `account.no-negative` | 1 | C |
| KER-016 | Nothing is changed in place | Any role, the owner of the tables included | SQL: update or delete on event, entry, entry line, document line, access log | The database refuses each | 1 | S |
| KER-017 | Random sequences | Either world | Thousands of random commands, valid and invalid | Every invariant holds after each: entries balance, nothing below zero where forbidden, history unchanged, numbers without gaps | 1 | P |
| KER-018 | Erasing a person | `P-ALICE` with a phone number and two versions | `tql party redact P-ALICE` | The personal fields are blank in every version; the chain verifies; an event names who asked and why | 2 | P |
| KER-019 | A hold for more than there is | 5 on hand, 3 already held | A hold of 3 | Exit 2, `account.no-negative`: available 2 | 2 | N |
| KER-020 | Posting more than the hold | A hold of 2 | `hold post` 3 | Exit 2; the hold is unchanged | 2 | N |
| KER-021 | A hold is resolved once | A hold posted in full | `hold void` on it | Exit 2: already resolved | 2 | N |
| KER-022 | Who owes | `shop-tiny` | `RECEIVABLE` +120.00 with party `P-ALICE`, `SALES` −120.00 | The balance of `RECEIVABLE` for `P-ALICE` is 120.00; for any other party 0 | 2 | P |
| KER-023 | Exact numbers | | Unit: 0.1 + 0.2 of a quantity; 0.10 + 0.20 of money | Exactly 0.3 and 0.30; money is held in whole minor units | 0 | B |
| KER-024 | Two times | `shop-tiny` | A journal effective yesterday | The effective time is yesterday; the recorded time is the database's clock now | 2 | P |
| KER-025 | A document does not change | A posted journal | SQL as the service role: change its total or a line | Refused. Only its status moves, and only by the kernel function | 1 | S |
| KER-026 | Locks do not deadlock | Two balances | Two commands that touch both, listed in opposite order, at once | Both finish; neither is ended as a deadlock | 1 | C |
| KER-027 | A merge keeps history | `P-ALICE` and a duplicate, each with entries | `tql party merge` | Both ids lead to the survivor; all entries are under it; an event records the merge; nothing was rewritten | 2 | P |
| KER-028 | An outside id maps once | `externalid map` of source `shop`, id `A-1` to `SHOE-38-BLK` | The same source and id mapped to `SHOE-39-BLK` | Exit 6 | 2 | N |
| KER-029 | The balance is the sum | After any case | The reconciliation | No difference between the balances and the entry lines | 1 | P |
| KER-030 | Days and hours are items too | `office-tiny` | A quantity entry: `BND-ENTITLEMENT` −14, `LEAVE-ANNUAL` +14 of `LEAVE-DAY` for `P-MEI` | Exit 0, with no change to the kernel | 2 | P |
| KER-031 | A new party role is data | Role `patient` added as data | `tql party add` with that role | Exit 0 | 2 | P |
| KER-032 | A closed variant | `SHOE-39-BLK` closed | An entry for it | Exit 4 | 2 | N |
| KER-033 | A posted hold says when it takes effect (M7, task 5d) | A hold `h1` | `tql hold post --hold h1 --effective-at <a time>`; again without it on another hold | The posted entry's day is the day given; without it, the service's day. A part posted with a day: the same. A time that does not read: exit 4 | 2 | P |
| KER-034 | A reversal says when it takes effect (M7, task 5d) | A posted journal | `tql event reverse --event <key> --effective-at <a time>`; again without it on another | The reversal's day is the day given; without it, the service's day | 2 | P |

### 4.2 Event history (P0-05)

| Id | Case | Given | When | Then | L | T |
|---|---|---|---|---|---|---|
| EVT-001 | One event, written last | `shop-tiny` | Any commit | Exactly one event, and it is the last row written in the transaction | 1 | P |
| EVT-002 | A repeated key | A committed journal | The same key and inputs again, by the same actor | The stored result, marked as replayed; nothing written | 2 | P |
| EVT-003 | A key reused | A committed journal | The same key with other inputs | Exit 6; nothing written | 2 | N |
| EVT-004 | Who, when, why, from what | `shop-tiny` | A commit by `agent-b` with a reason and a source | The event holds the actor, the person it acted for, both times, the reason and the source | 2 | P |
| EVT-005 | No personal value in an event | `shop-tiny` | `tql party add` with a phone number | The event holds the record's id, not the number | 1 | S |
| EVT-010 | The chain | A day of events | `tql audit verify`; then SQL as the owner changes one event's payload; then verify again; the same with that one event's hash worked out anew | Verifies; then fails at that event; then at the event after it, which points to the old hash | 1 | S |
| EVT-011 | A reversal | A committed journal | `tql event reverse` | Balances exactly as before it; both events remain; the second points to the first | 2 | P |
| EVT-012 | Order | `shop-tiny` | 100 commits at once | Sequence numbers 1 to 100 with no gap and no repeat | 1 | C |
| EVT-013 | Reversed once | A reversed event | `event reverse` on it again | Exit 2: already reversed | 2 | N |
| EVT-014 | A reversal that would break an invariant | A receipt of 4, of which 3 have since left | `event reverse` on the receipt | Exit 2, `account.no-negative` | 2 | N |
| EVT-015 | The feed | 5 events | `tql event list --after 2`; then a wait on the feed while a commit happens | Events 3, 4, 5 in order; the wait returns with the new event | 2 | P |
| EVT-016 | As of a date before it existed | A party added today | `record get --as-of` yesterday | Not found | 2 | B |
| EVT-017 | A missing or moved event | A day of events | SQL as the owner: delete one event; swap two | Verification fails each time and says where | 1 | S |
| EVT-018 | The latest hash | A day of events | `audit verify`, twice | The same latest hash, equal to that of the last event | 2 | P |
| EVT-019 | The chain across the switch to SHA-512 | A day of events, then the migration, then another day | `tql audit verify` | Verifies; the latest hash is 64 bytes; the rows before carry `sha256`, the rows after `sha512` | 2 | P |
| EVT-020 | No way back down | EVT-019 done | SQL as the owner: relabel one `sha512` row `sha256`; then, restored, put a `sha256` row after a `sha512` row | Verify fails at that row each time; the second names the step back | 1 | S |
| EVT-021 | The switch changes nothing already written | A day of events | The migration | Every existing hash, previous hash and inputs digest is byte for byte as before, labelled `sha256` | 1 | B |

## 5. Cases of M3: access and structure

### 5.1 Access (P0-06)

The can-and-cannot table. One case for each role tries every cell. "Limit" means inside the actor's limits.

| Case | Role | Master data | Journals | Configuration | Approvals | Audit trail | Cost fields | Personal fields |
|---|---|---|---|---|---|---|---|---|
| ACC-010 | Owner | Change | Post | Change | Decide | Read | See | See |
| ACC-011 | Manager | Change | Post, limit | Fields only | Decide, limit | No | See | See |
| ACC-012 | Staff | Read; add customers | No | No | No | No | No | See |
| ACC-013 | Accountant | Read | Read | No | No | Read | See | No |
| ACC-014 | Assistant agent | Read; add customers | No | No | Never | No | No | As its person |
| ACC-015 | Back-office agent | As its person | As its person, limit | Propose only | Never | No | As its person | As its person |

| Id | Case | Given | When | Then | L | T |
|---|---|---|---|---|---|---|
| ACC-001 | The table above | `shop-tiny` | Cases ACC-010 to ACC-015 | Every "No" is exit 5 with nothing written; every allowed cell is exit 0 | 2 | P |
| ACC-002 | Limits | `mgr`: SGD 2,000.00 a journal, 10 journals a day | A journal of 2,000.00; of 2,000.01; an eleventh journal in the day; an eleventh after one of the ten was reversed | Exit 0; exit 5; exit 5; exit 5 (a reversed command still counts for the day) | 2 | B |
| ACC-003 | A dead credential | A credential expired; one revoked | Any command with each | Exit 5 | 2 | N |
| ACC-004 | A wrong query | `staff`, scoped to `SHOP-BUGIS` | SQL in the service's session for `staff`: select every document | Only documents of `SHOP-BUGIS` come back | 1 | S |
| ACC-005 | A hidden field | `cost_note` of class cost | `staff` reads the item | The field is not in the reply | 2 | P |
| ACC-006 | An agent has no more than its person | `agent-a` acts for `staff` | It tries a journal; then adds a customer | Exit 5; then exit 0, and the event names the agent and `staff` | 2 | N |
| ACC-007 | An agent cannot approve | `agent-b` acts for `mgr`, who may approve | It approves a held command | Exit 5 | 2 | N |
| ACC-009 | No credential, or nonsense | | A command with none; with random text | Exit 5 each time, with no hint of why | 2 | S |
| ACC-016 | A role of the business's own | Role `stock-keeper` with one permission | It is granted; used; revoked; used again | Exit 0 where permitted; after the revoke, exit 5 on the next command | 2 | P |
| ACC-017 | Who may change access | `mgr` | `tql permission set` | Exit 5. The same by `owner` is exit 0 and an event | 2 | N |
| ACC-018 | Approval above one's limit | A journal of 3,000.00 held | `mgr` (limit 2,000.00) approves | Exit 5; `owner` approves: exit 0 | 2 | B |
| ACC-019 | Own records only | A role scoped to its own records | It reads a record another actor made | Not found | 2 | N |
| ACC-020 | A grant has dates | A grant from tomorrow; one that ended yesterday | A command under each | Exit 5 each | 2 | B |
| ACC-021 | Sensitive reads are logged | `mgr` | Reads `P-ALICE` with the phone number | The access log has who, which record, which field classes and when | 2 | P |
| ACC-022 | Failed sign-ins are logged | | Three commands with a wrong credential | Three rows in the access log | 2 | S |
| ACC-023 | A disabled actor | `staff` | `tql actor disable staff`; then a command by `staff` | Exit 5; earlier events still name `staff` | 2 | N |
| ACC-024 | An agent whose person is disabled | `staff` disabled | `agent-a` acts | Exit 5 | 2 | N |
| ACC-025 | Credentials across the switch | One credential made before the migration, one after | A command with each; then each with a wrong secret | The two sign in (the new one stored as 64 bytes, `sha512`); the wrong ones exit 5 and are logged | 2 | B |
| ACC-026 | The accounts within sight (M7, task 8b) | `mgr`, a manager at `RETAIL` over `SHOP-BUGIS`; `wh`, a manager at `WHOLESALE`; a location in each; the business's two boundaries, the customers' one empty | `account.list` as each; as the accountant by kind and by unit; for a unit that does not exist; as a person with no grant | `mgr` sees `LOC-BUGIS` and both boundaries, not `LOC-WH`; `wh` the reverse; the empty boundary is listed; a unit filter takes the units under it and never widens sight; an unknown unit is exit 4; no grant is exit 5 | 1 | N |

`ACC-008` is kept for isolation between businesses, which comes with the hosted service.

**Moved by the M3 design (30 November 2026, `../m3-access-structure.md`, section 3):** ACC-005 is proven in M5, where
custom fields and the `cost` class arrive; ACC-007 and ACC-018, and the approval cells of ACC-010, 011, 014 and 015,
are proven in M4, where held commands arrive; "fields only" (ACC-011) in M5 and "propose only" (ACC-015) in M4.
GAT-021 moves the other way, from M4 to M3: it needs actors, which arrive in M3. The cases themselves are unchanged.

### 5.2 Structure (P0-13)

| Id | Case | Given | When | Then | L | T |
|---|---|---|---|---|---|---|
| ORG-001 | A grant at a unit | `mgr` at `RETAIL` | Reads documents of `SHOP-BUGIS`; of `WHOLESALE` | The first come back; the second do not | 2 | P |
| ORG-002 | A document with no unit given | `shop-tiny` | A journal on `LOC-BUGIS`; one with no location | Unit `SHOP-BUGIS`; unit `ROOT` | 2 | P |
| ORG-003 | A dimension value that cannot be used | `shop-tiny` | A line with project `NOPE`; with a closed value | Exit 4, naming the value | 2 | N |
| ORG-004 | A unit moves | Documents in `SHOP-BUGIS` | `tql unit move SHOP-BUGIS --under WHOLESALE` | The documents keep their unit; the move is an event | 2 | P |
| ORG-005 | Closing a unit | `SHOP-BUGIS` with an open document; then none | `tql unit close` | Exit 2; then exit 0. A closed unit takes no new document and keeps its history | 2 | N |
| ORG-006 | No circle | `RETAIL` and `SHOP-BUGIS` under it | `unit move RETAIL --under SHOP-BUGIS` | Exit 2 | 2 | N |
| ORG-007 | A grant follows the tree | `mgr` at `RETAIL`; `SHOP-BUGIS` moved under `WHOLESALE` | `mgr` reads `SHOP-BUGIS` documents | They no longer come back; a grant at `WHOLESALE` now reaches them | 2 | P |
| ORG-008 | A value has dates | `POPUP-DEC`, valid 1 to 31 December 2026 | Lines dated 30 November, 1 December, 31 December, 1 January | Exit 4, 0, 0, 4 | 2 | B |
| ORG-009 | One value for each dimension | `shop-tiny` | A line with two projects | Exit 4 | 2 | N |
| ORG-010 | A retired dimension | `channel` retired | A new line with a channel; a read of an old line | Exit 4; the old line still shows its channel | 2 | P |
| ORG-012 | A line belongs to its document's unit | A journal of `SHOP-BUGIS` | A line naming `WHOLESALE` | Exit 4 | 2 | N |
| ORG-014 | A shop closes empty and stays empty | Goods in it, more or less than none; goods on their way to it; an open count; a hold; then none. A move into it and a close at one moment | `tql unit close`; then moves to it, by transit too, and an earlier paper taken back | Exit 2, each with its rule and what to do; then exit 0; then exit 2, `unit.closed`. The close waits for the move and is refused | 2 | N |
| ORG-015 | A closed unit opened again | `SHOP-BUGIS` closed, `RETAIL` above it closed after it | `tql unit open` of each | Exit 2 while the one above is closed; then exit 0, with the time it was closed; it takes papers again | 2 | P |
| ORG-013 | The root stays | `ROOT` | `unit close ROOT`; `unit move ROOT` | Exit 2 each | 2 | N |

## 6. Cases of M4: the gate and the command line

**The M4 design (30 November 2026, `../m4-gate-tql.md`, section 3) moves no case.** GAT-023 is proven with the
threshold kind of rule (M4, task 4); RUL-001, 002 and 005 stay in M5, on the expression kind. The approval cells of
ACC-010, 011, 014 and 015 and "propose only" (ACC-015), moved here by the M3 design, are proven in M4's tasks 5, 6
and 10.

### 6.1 Gate (P0-07)

| Id | Case | Given | When | Then | L | T |
|---|---|---|---|---|---|---|
| GAT-001 | A dry run writes nothing | `shop-tiny` | `tql journal post --dry-run` | A preview with a state token; record unchanged | 2 | P |
| GAT-002 | Commit equals preview | A preview | The same command committed | Documents, entries and balances are those of the preview, field by field | 2 | P |
| GAT-003 | Malformed input | | A journal with a text where a number belongs | Exit 4, naming the field | 2 | N |
| GAT-004 | A command that does not exist | | `tql nonsense do` | Exit 4 | 2 | N |
| GAT-005 | A dry run of a refusal | 5 on hand | A dry run of −6 | The same refusal as the commit would give: exit 2, same rule, same facts | 2 | N |
| GAT-010 | No credential | | Any command | Stops before the command is looked at; exit 5 | 2 | S |
| GAT-011 | A stale token | A preview that read `LOC-BUGIS` | Another actor moves that balance; then the commit with the token | Exit 6; nothing written | 2 | C |
| GAT-012 | Held for approval | `mgr` | A money journal of 600.00 | Exit 3; an `approval.request` event names the command, the proposer, the rule and who may approve; no balance moves | 2 | P |
| GAT-013 | Proposer cannot approve; a request can expire | The held journal | `mgr` approves it; later nobody decides in time | Exit 5; then an `approval.expire` event by the job actor | 2 | N |
| GAT-014 | A crash in the middle | A journal being committed | The service is killed; then the same key again | Nothing half-written; the retry commits once | 1 | F |
| GAT-015 | A commit without a token | The preview of GAT-011, the balance moved | The commit with no token | It is judged on the new state: exit 0 or a refusal, never the old preview | 2 | C |
| GAT-016 | The token covers records too | A preview that read `P-ALICE` | `P-ALICE` is updated; then the commit with the token | Exit 6 | 2 | C |
| GAT-017 | Approved | The held journal of 600.00 | `owner` approves | Exit 0; the event names `mgr` as proposer and `owner` as approver. The same approval sent again under its key gives back the first answer (the same result), marked as a replay, and writes nothing; under that key the proposer, another approver, or the approver for another request get a conflict | 2 | P |
| GAT-018 | Approved, but no longer valid | A held sale of the last pair; the pair is sold meanwhile | `owner` approves | Exit 2, `account.no-negative`; the request is closed as refused. The same approval sent again under its key answers that refusal again, as it was given (its code too: exit 5 when the proposer lost its right meanwhile), marked as a replay, and writes nothing; never done (exit 0) | 2 | N |
| GAT-019 | Rejected | A held journal | `owner` rejects; then approves | The request is closed; the approval is exit 2 | 2 | N |
| GAT-020 | The order of the checks | `staff`, who may not post journals | A journal with malformed input | Exit 5, not 4: permission to run the command is checked before its input is read | 2 | S |
| GAT-021 | A key belongs to its actor | A journal committed by `mgr` | `owner` sends the same key and inputs | Exit 6: the stored result is not handed to another actor | 2 | S |
| GAT-022 | All or nothing | A command whose plan has two entries; the second is unbalanced | The commit | Exit 2; nothing of the first entry is written | 1 | N |
| GAT-023 | A warning | A rule with the effect warn | A command it matches | Exit 0, with the warning in the reply | 2 | P |
| GAT-024 | A command that runs too long | A statement time limit | A command made to exceed it | Exit 1, retry true; nothing written | 1 | F |
| GAT-025 | The database is down | The database stopped | Any command | Exit 1, retry true; nothing is queued | 1 | F |
| GAT-026 | The envelope | | Every reply of every case | `ok`, `type`, `schema_version`, `correlation_id`; then a result or an error | 2 | P |
| GAT-027 | A repeat across the switch | A journal committed before the migration | The same key and inputs after it; then the same key with other inputs | The stored result, marked as replayed; then exit 6, as EVT-003 | 2 | B |
| GAT-028 | A token from before the switch | A preview token without its algorithm | The commit with it | Exit 6, a stale preview, as GAT-011; a new preview's token carries `sha512` | 2 | N |
| GAT-029 | One's own request may be read | A clerk with no approval right; their agent's journal is held | The agent and the clerk read it while it waits, and after it is approved, rejected, refused, expired; others read it | Exit 0 for both, with the status and the event that decided it; exit 5 for anyone else without the right, in the same words as for a number that does not exist | 2 | S |
| GAT-030 | A dry run of a decision decides nothing | A held journal; or one the gate would refuse, its proposer's right revoked meanwhile | `owner` sends `approval approve`, or `approval reject`, with `--dry-run` and a key; then the same without `--dry-run`, with the same key | The dry run writes no event, keeps no refusal and leaves the request pending: an approval shows the held command's preview, a rejection the request it would reject, one that would be refused the same refusal as the decision (exit 5 here), with the same code. The decision after it, under the same key, decides once (committed, rejected, or refused with that refusal) | 2 | N |
| GAT-031 | A business of one person | The owner and their agent; a rule holds journals over 500.00 for approval; nobody else may approve | The agent posts 600.00; the owner approves | Held (exit 3), `approvers` names the owner; approved by the owner, for whom the agent asked, and the event says so. With a manager there it is the manager's: exit 5 for the owner, naming who decides. A manager's agent waits for the owner as ever | 2 | N |
| GAT-032 | Who could decide is asked when it is decided | GAT-031, held | A manager joins; or one is there whose own limit is lower than the amount | The first takes it over at once. The second could not decide it, so the owner does | 2 | N |
| GAT-033 | One's own command with nobody to ask | GAT-031's rule, no other person | The owner posts 600.00 themselves; the same under a rule that refuses | Recorded, with a warning that names the rule, and `nobody_to_ask` in the event; a dry run says the same. The rule that refuses refuses (exit 2) | 2 | N |
| GAT-034 | Alone, decided on the page | GAT-031's owner, enrolled on the approval page | `tql approval approve`; then the page | Exit 2 with the link, nothing recorded; the page says that nobody else may approve it, and there it is decided; the event keeps `nobody_else`. Without a page the key decides, with a warning | 2 | S |
| GAT-035 | The same asked twice | An agent's sale waits; the same under another key, written otherwise | The second is asked; then the first approved | The answer to the second names the first and the command that takes it back; `approval.get` and `approval.list` say "Like APR-000001, approved by owner today at 14:02 (S-000001)" to who may see it. Not like it: other goods for the same sum, two customers, two orders, yesterday's, one undone. A delivery at another cost is like it for every reader | 2 | N |
| GAT-036 | Booked while a page is open | GAT-035's two requests, each on a page; also both pressed in one second | The first approved, then the second page's Approve | 409: nothing recorded, the request waits, the page shows the first above the button; the next press records it | 2 | S |
| GAT-037 | An agent's proposal, with its person's key | A manager enrolled on the page; their agent may only propose | `tql approval approve` with the manager's key; then the page | Exit 2 with the link, nothing recorded; the page records it. Not enrolled: the key decides | 2 | S |

### 6.2 Command line (P0-10)

| Id | Case | Given | When | Then | L | T |
|---|---|---|---|---|---|---|
| CLI-001 | The reply | | `tql journal post` | One JSON envelope; exit 0 | 2 | P |
| CLI-002 | A refusal | | A refused command | Exit 2; the error object names the rule | 2 | N |
| CLI-003 | For machines and for people | | The same read with output piped; on a terminal | JSON; a readable table | 2 | P |
| CLI-004 | It never asks | Input closed | A command missing a required input | Exit 4, naming the input; no prompt, no wait | 2 | N |
| CLI-010 | Every command is reachable | The registry | Each registry command through `tql` | None is missing | 2 | P |
| CLI-011 | Describe | | `tql describe journal.post` | Input schema, permission, rules with layer and words, examples, error codes, registry version | 2 | P |
| CLI-012 | A file of commands | A file of 20 commands | `tql apply -f` | 20 outcomes in one report | 2 | P |
| CLI-013 | Only what was asked | 30 events | `--fields`, `--limit 10`, `--cursor` | Only those fields; 10 rows; the cursor continues without a gap or a repeat | 2 | P |
| CLI-014 | Each exit code | | One case for each of 0 to 6 | Each code is shown by a case in this document | 2 | P |
| CLI-015 | Replayed | A committed command | The same key again | The stored result, marked as replayed; exit 0 | 2 | P |
| CLI-016 | The list of commands | | `tql commands --json` | Every command with one line on what it does | 2 | P |
| CLI-017 | A changed registry | A field is added | The next `tql` command | `tql` takes the new registry; no stale command or field | 2 | P |
| CLI-018 | A file with a bad line | A file of 5 commands, the third refused | `tql apply -f`; then with `--stop-on-error` | Five outcomes, exit 2 (the worst); then three outcomes and it stops | 2 | N |
| CLI-019 | The credential stays private | A credential in the environment | A failing command with full error output | The credential appears nowhere in the output | 2 | S |
| CLI-021 | Status | | `tql status` | Schema version, last event, last backup, last verification | 2 | P |
| CLI-022 | The service is away | The service stopped | Any command | Exit 1 with an error object, retry true | 2 | F |

## 7. Cases of M5: dictionary, expressions, rules, calculations

**Placed by the M5 design (1 December 2026, `../m5-dictionary-rules-calculations.md`, section 12):** ACC-005 and ACC-011's "fields only" (moved here by the M3 design) are proven in M5's task 5. Four things the cases need are named by that design: a fifth field class, `bank` (RUL-012); the core command `calculation.post`, which posts a computed value before any module exists (CAL-003); `rule check`, which checks and words an expression without saving it; and `task.list` and `task.close` for a flag (CAL-006). The cases themselves are unchanged.

### 7.1 Dictionary (P0-08)

| Id | Case | Given | When | Then | L | T |
|---|---|---|---|---|---|---|
| DIC-001 | A field is added | | `tql field add` `warranty_months` on items | The next `item add` accepts and checks it | 2 | P |
| DIC-002 | Renamed, retired | `season` with values | `field rename`; later `field retire` | Old data is read under the new name; after retiring, old values stay readable and no new value is taken | 2 | P |
| DIC-003 | A core field stays | | Remove a core field; change its type | Exit 2 each | 2 | N |
| DIC-004 | Personal | A custom field marked personal on parties | A party is added with a value | The value is not in the event | 1 | S |
| DIC-005 | Required | A required custom field | A command without it | Exit 4, naming the field | 2 | N |
| DIC-006 | Allowed values and defaults | `season`: `SS26`, `AW26`, default `SS26` | Value `XX99`; no value | Exit 4; the default is applied | 2 | B |
| DIC-007 | Types | A number field; a date field | Text in the number; a wrong date | Exit 4 each | 2 | N |
| DIC-008 | Who may set a field | A field only a Manager may edit | `staff` sets it | Exit 5 | 2 | N |
| DIC-009 | The old name | `season` renamed to `collection` | A command using `season` | Exit 4, pointing to the new name | 2 | N |
| DIC-010 | On a line | A custom field on document lines | A journal with one good line and one bad | Exit 4, naming the line | 2 | N |
| DIC-011 | An agent proposes | `agent-b` | `tql field add` | Exit 3: held for a person | 2 | P |
| DIC-012 | What is marked internal is told to nobody without the class | An item with a field of the class internal and one of the class cost, its variants with an internal one, a line with an internal one; a held change of the item; an items file and a platform's file with such columns; a field renamed, one retired | Every read, by somebody who may do everything but holds no class, by staff, by the bookkeeper and by the owner's agents | No answer holds their values, in a list, a file, a report's names, an event or a file's samples; `withheld` names the fields; what is public stays; a person who may decide the held change sees it whole; the service's role can't read the bare column | 2 | S |

### 7.2 Expressions (P0-14). All are unit tests of the evaluator

| Id | Case | When | Then | L | T |
|---|---|---|---|---|---|
| EXP-001 | The reference set | Each expression of the set | Its stated value | 0 | P |
| EXP-002 | A type error | A number compared with a text | Refused when saved, with the position | 0 | N |
| EXP-003 | Decimals | 0.1 + 0.2 | Exactly 0.3; no floating point anywhere | 0 | B |
| EXP-004 | Too large | An expression over the size limit; one over the step limit | Refused each | 0 | S |
| EXP-005 | In words | Each expression of the set | Words that say what it does | 0 | P |
| EXP-006 | Every expression ends | Thousands of random valid expressions | Each returns | 0 | P |
| EXP-007 | Order of operations | 2 + 3 * 4; (2 + 3) * 4 | 14; 20 | 0 | P |
| EXP-008 | Money of two currencies | An amount in SGD compared with one in USD | A type error when saved | 0 | N |
| EXP-009 | Membership | A value `in` a list; text in another case | True; false (text is compared exactly) | 0 | P |
| EXP-010 | Over lines | `sum`, `count`, `min`, `max` over three lines; over none | The right values; 0, 0, and an error for `min` and `max` | 0 | B |
| EXP-011 | Between dates | Full years from 15 March 2025 to 1 January 2027; days across a leap day | 1; the right count | 0 | B |
| EXP-012 | A lookup with no row | A key the table does not hold | An evaluation error | 0 | N |
| EXP-013 | Division by zero | | An evaluation error | 0 | N |
| EXP-014 | A fact that does not exist | An expression naming an unknown fact | Refused when saved, listing the facts it may use | 0 | N |
| EXP-015 | A number too large | A product beyond the range | An error, never a wrapped value | 0 | B |
| EXP-016 | Division | 1 / 3 | A decimal at the stated scale, the same on every run | 0 | B |

### 7.3 Rules (P0-09)

| Id | Case | Given | When | Then | L | T |
|---|---|---|---|---|---|---|
| RUL-001 | Around a limit | `journal.limit` at 500.00 | Journals of 499.99, 500.00, 500.01 by `mgr` | Exit 0, 0, 3 | 2 | B |
| RUL-002 | A rule changes on a date | The limit is 500.00 until 30 November and 300.00 from 1 December | A journal of 400.00 dated 30 November; one dated 1 December | Exit 0; exit 3 | 2 | B |
| RUL-003 | The strictest wins | One rule warns, one asks for approval, one refuses | A command all three match | Exit 2 | 2 | N |
| RUL-004 | A lower layer cannot loosen | A module rule refuses; a business rule allows | The command | Exit 2 | 2 | N |
| RUL-005 | A rule at a unit | A limit of 100.00 set at `SHOP-BUGIS` | A journal of 200.00 in `SHOP-BUGIS`; in `WHOLESALE` | Exit 3; exit 0 | 2 | P |
| RUL-006 | A refusal explains itself | | Any refusal | The rule id, its layer, a plain sentence, and the facts that would satisfy it | 2 | P |
| RUL-007 | A retired rule | `journal.limit` retired from 1 December | Journals of 600.00 dated 30 November and 1 December | Exit 3; exit 0 | 2 | B |
| RUL-008 | A rule not yet in force | A rule valid from next month | A command today; a command dated next month | Not applied; applied | 2 | B |
| RUL-009 | Every refusing rule is named | Two rules refuse | The command | Both are named, the stricter layer first | 2 | N |
| RUL-010 | The same every time | A plan and its rules | Unit: the verdict, a thousand times | The same verdict; the evaluator does no input or output | 0 | P |
| RUL-011 | A rule that cannot be evaluated | A rule whose lookup has no row | A command it matches | Exit 2: a rule that cannot be evaluated never allows | 2 | N |
| RUL-012 | A sensitive change to a master record | A rule: a change to a field of class bank needs approval | `party update` of such a field by `mgr` | Exit 3 | 2 | P |
| RUL-013 | An agent proposes a rule | `agent-b` | `tql rule set` | Exit 3: held for a person | 2 | P |
| RUL-014 | A follow-up | A rule with the effect follow-up | A command it matches | Exit 0; then the follow-up runs once as its own command, with its own event that names the first as its cause | 2 | P |

### 7.4 Calculations (P0-15)

| Id | Case | Given | When | Then | L | T |
|---|---|---|---|---|---|---|
| CAL-001 | A lookup by date | `leave.days` changed from 1 January 2027 | Lookups for 31 December 2026 and 1 January 2027 | The old row; the new row | 0 | B |
| CAL-002 | The same every time | | Unit: one calculation, the same inputs and date, a thousand times | The same value | 0 | P |
| CAL-003 | Where a value came from | `office-tiny` | The entitlement of `P-MEI` for 2027 is credited | 15 days (14, plus 1 full year); a derivation names the calculation, its version, the record version and the rate row | 2 | P |
| CAL-004 | Adjust | `P-MEI` promoted to `G3` from 1 July 2027 | The recheck runs | Only the difference for the rest of the year is credited, as a new entry that names the promotion as its cause | 2 | P |
| CAL-005 | Keep | A value from `sample.keep`; its input changes | The recheck | Nothing in the past changes | 2 | P |
| CAL-006 | Flag | A value from `sample.flag`; its input changes | The recheck | One task for a person; nothing else is written | 2 | P |
| CAL-007 | Recheck is a preview | The promotion of CAL-004 | `tql calculation recheck --dry-run` | It shows the difference; record unchanged | 2 | P |
| CAL-008 | Explain | The value of CAL-003 | `tql explain` | The formula, the inputs and their values | 2 | P |
| CAL-009 | Rows do not overlap | A row for `G2` from 1 January 2026 | A second row for `G2` covering the same days | Exit 2 | 2 | N |
| CAL-010 | Inputs are declared | A calculation whose formula uses a field it does not declare | `tql calculation define` | Exit 4 | 2 | N |
| CAL-011 | The recheck does not repeat itself | CAL-004 done | The recheck again | Nothing is written | 2 | P |
| CAL-012 | Two inputs at once | Grade and join date both change in one command | The recheck | One adjustment for each value, not two | 2 | B |
| CAL-013 | A new version of a formula | `leave.entitlement` version 2 from 1 January 2028 | A value credited in 2027 is explained | It still shows version 1 | 2 | P |
| CAL-014 | The chain of a value | CAL-004 done | `tql explain` on the balance | The first credit and the adjustment, each with its reason | 2 | P |
| CAL-015 | A corrected join date | `P-MEI`'s join date corrected to 15 March 2024 | The recheck | One more day for 2027, linked to the correction | 2 | P |

## 8. Cases of M6: jobs, bypass, operations, whole worlds

| Id | Case | Given | When | Then | L | T |
|---|---|---|---|---|---|---|
| JOB-001 | A tampered balance | SQL as the owner changes one balance | The reconciliation job | It reports that account and item, and raises a task | 1 | S |
| JOB-002 | Things left undecided | A held command; an open hold; both past their time | The job worker | Each expires as an event of the job actor | 2 | P |
| JOB-003 | The nightly verification | A day of events | The job | It verifies the chain and records the latest hash | 2 | P |
| JOB-004 | A worker that dies | A job taken by a worker that is killed | Time passes its lock | Another worker runs it; its effect happens once | 1 | F |
| JOB-005 | Nothing to reconcile | Clean data | The reconciliation job | No difference; nothing written | 2 | P |
| JOB-006 | Jobs are actors | | Any job that writes | Its events name the job actor | 2 | P |
| BYP-001 | SQL as the service | The service's role | Insert, update, delete on every kernel table | Each refused | 1 | S |
| BYP-002 | Forged headers; two events | | A request that claims another actor in a header; a transaction that tries to write two events | The actor is taken from the credential only; the second event is refused | 1 | S |
| BYP-003 | Keys under load | | The same 100 keys sent ten times each, at once | 100 commands recorded, once each | 1 | C |
| BYP-005 | Injection | | SQL text in a custom field, in a rule's condition, in a command-line argument | Each is stored or refused as data; no statement runs | 1 | S |
| BYP-006 | The kernel function is the last line | The service's role | It calls the posting function directly with an unbalanced entry | The function refuses | 1 | S |
| BYP-007 | Input too large | | A request body beyond the size limit; one nested a thousand deep | Exit 4; the service stays up | 1 | S |
| OPS-001 | Backup and restore | A day of events | Back up; restore on a clean machine | The restored chain verifies; balances are equal | 2 | F |
| OPS-002 | The budgets | The busy-shop profile on a small machine | Measure | A command under 300 ms at the 95th percentile; at least 50 commands a second; a read "as of" under 200 ms; one year's chain verified under 2 minutes; the service under 300 MB. Each figure is recorded, met or not | 2 | P |
| OPS-003 | Migrations | A database at an unknown, newer schema version | The service starts | It refuses to start. On a known older version it migrates forward once | 2 | F |
| OPS-004 | Logs hold no secrets | Either world run in full | The logs searched for the fixtures' phone numbers and credentials | None found | 2 | S |
| OPS-005 | Health | | The health address; `tql status` | Alive; the status of CLI-021 | 2 | P |
| OPS-012 | The night's result in the morning | A reconcile that failed at night; then a thousand runs of the jobs of every tick | `tql status` | The failed run is there, with why; one that runs, was cut off, was missed or never ran says so, and how the one before it ended; runs that did nothing go after 30 days, part by part, the last of each kind stays | 2 | N |
| OPS-013 | A shop upgraded late | More old runs of the frequent jobs than one statement deletes in its time | The night's clean-up | They go part by part; what a night has no time for goes the next; a clean-up that fails is said beside the files' answer and doesn't fail it | 2 | F |
| OPS-006 | A hard stop | A world being run | The service is killed and restarted, three times | The run completes; nothing is half-written; the chain verifies | 2 | F |
| OPS-007 | A wrong address | A wrong database address in the configuration | The service starts | A clear error and a stop; no endless retry | 2 | F |
| DEP-001 | The crate graph | The workspace | The dependency check | Only the edges of `DEPENDENCIES.md`, section 4 | 0 | P |
| DEP-002 | The foreign keys | After the migrations | The catalog test | Each key points to its own schema or a lower one | 1 | P |
| EXT-001 | The seams for later | After the migrations | The catalog test | Each table carries the business; each unique key begins with it; no kernel function takes a business as an argument | 1 | P |
| W1-001 | One day of the shop (M1) | `shop-tiny` | Day 1 through `tql` | The record equals the answer key of SIM-003 | 2 | P |
| W1-010 | Four weeks of the shop | `shop-tiny` extended to four weeks of quantity and money journals, holds and reversals | The whole run through `tql`, checked at each day end | Equal to the answer key every day | 2 | P |
| W1-011 | The same world twice | The run of W1-010 | The same seed in a fresh database | The same hash of the tables | 2 | P |
| W1-012 | The same file twice | The command file of W1-010 | Applied again to the same database | Every command is replayed; the state is unchanged | 2 | P |
| W2-010 | Four weeks of the office | `office-tiny`: entitlements, leave taken as holds and posts, hours | The whole run through `tql` | Equal to its answer key, with no change to the kernel | 2 | P |
| W2-011 | A year in the office | A promotion in July and a corrected join date | The run | Leave balances equal the answer key | 2 | P |

## 9. Coverage

### 9.1 Every requirement of the phase has its cases

| Requirement | Cases |
|---|---|
| F-ID-1 Every actor has an identity | ACC-010 to ACC-015, ACC-023, JOB-006 |
| F-ID-2 Every change names who, when, why, from what | EVT-004, ACC-006, GAT-017 |
| F-RB-1 Permission with scope and limits | ACC-001, ACC-002, ACC-019, ACC-026, ORG-001 |
| F-RB-2 Starter roles; the business adds its own | ACC-010 to ACC-016 |
| F-RB-3 Separation of duties | GAT-013, ACC-018 |
| F-RB-4, F-AG-7 An agent has no more than its person | ACC-006, ACC-024 |
| F-AG-6 An agent cannot approve | ACC-007 |
| F-DD-1 The data dictionary | DIC-005 to DIC-008 |
| F-DD-2 Custom fields without code | DIC-001, DIC-002, DIC-003, DIC-009, DIC-010, DIC-011 |
| F-MD-1 One master record | KER-010, KER-027 |
| F-MD-2 Merge keeps history | KER-027 |
| F-MD-3 Outside ids | KER-028 |
| F-MD-4 Sensitive changes can need approval | RUL-012 |
| F-MD-5 Roles and item kinds are data | KER-030, KER-031, SIM-004, W2-010 |
| F-HI-1 Nothing changed in place | KER-016, KER-025, EVT-011, BYP-001 |
| F-HI-2 As it was on a date | KER-010, EVT-016 |
| F-HI-3 Erasure | KER-018, EVT-005, DIC-004, OPS-004 |
| F-CM-1 Every change is a command | BYP-001, KER-004, CLI-010 |
| F-CM-2 Dry run | GAT-001, GAT-002, GAT-005, GAT-030 |
| F-CM-3 A key; a repeat changes nothing | EVT-002, EVT-003, GAT-021, BYP-003, W1-012 |
| F-CM-4 In full or not at all | GAT-022, GAT-014, OPS-006 |
| F-CM-5 A refusal names the rule and the facts | KER-005, RUL-006, RUL-009 |
| F-CM-6 State token | GAT-011, GAT-015, GAT-016 |
| F-RU-1 Five layers | RUL-003, RUL-004, KER-003 |
| F-RU-2 Condition and effect | RUL-001, GAT-023, RUL-014 |
| F-RU-3 A fixed engine | RUL-010, RUL-011, EXP-006 |
| F-RU-4 Dates | RUL-002, RUL-007, RUL-008 |
| F-RU-5 Stricter wins | RUL-003, RUL-004, RUL-005 |
| F-RU-6 Rate tables | CAL-001, CAL-009 |
| F-RU-7 Calculations | CAL-002, CAL-003, CAL-010 |
| F-RU-8 Where a value came from; a stated policy for change | CAL-003 to CAL-008, CAL-011 to CAL-015 |
| F-WF-1 Statuses and moves | KER-012 |
| F-WF-2 Approvals as commands | GAT-012, GAT-013, GAT-017 to GAT-019 |
| F-CL-1 Everything in `tql` | CLI-010, CLI-016 |
| F-CL-2 JSON and tables | CLI-003 |
| F-CL-3 Dry run and key on every write | GAT-001, CLI-015 |
| F-CL-4 Exit codes and the error object | CLI-014, CLI-002, CLI-022 |
| F-CL-5 Describe | CLI-011 |
| F-CL-6 A file of commands | CLI-012, CLI-018 |
| F-AG-3 Undo is a reversal | EVT-011, EVT-013, EVT-014 |
| F-OR-1 Organisation units | ORG-001, ORG-002, ORG-004 to ORG-007, ORG-013 to ORG-015 |
| F-OR-2 Grants and rules by unit | ORG-001, ORG-007, RUL-005 |
| F-OR-3 Dimensions | ORG-003, ORG-008, ORG-009, ORG-010 |
| F-OR-9 One business now, the seams kept | EXT-001 |
| F-ST-8 Holds (the kernel part) | KER-013, KER-014, KER-019, KER-020, KER-021 |
| F-VE-1 The simulator | SIM-001 to SIM-009, W1-010, W2-010 |
| F-VE-6 Test first, with evidence | BLD-003, BLD-005, BLD-007, BLD-008, BLD-009 |

### 9.2 Every command, every outcome

| Command group | Normal | Refused or invalid | Repeat | Reversal | Dry run |
|---|---|---|---|---|---|
| `journal.post`, `hold.post`, `hold.void` | KER-001, KER-002, KER-013, KER-014 | KER-003 to KER-007, KER-019 to KER-021 | EVT-002, EVT-003 | EVT-011, EVT-014 | GAT-001, GAT-005 |
| Master data: `party.*`, `item.*`, `variant.*`, `account.add`, `externalid.map` | KER-010, KER-027, KER-031 | KER-009, KER-028, KER-032 | W1-012 | W1-010 | SIM-006 |
| `party.redact` | KER-018 | ACC-012 | W1-012 | Cannot be reversed: EVT-013 names it | SIM-006 |
| Access: `actor.*`, `credential.*`, `role.*`, `permission.set` | ACC-016, ACC-023 | ACC-017, ACC-003 | W1-012 | W1-010 | SIM-006 |
| Organisation: `unit.*`, `dimension.*`, `dimvalue.*` | ORG-004, ORG-010 | ORG-005, ORG-006, ORG-013 | W1-012 | W1-010 | SIM-006 |
| Dictionary: `field.*` | DIC-001, DIC-002 | DIC-003, DIC-009 | W1-012 | W1-010 | SIM-006 |
| Rules: `rule.set`, `rule.retire` | RUL-001, RUL-007 | RUL-013 | W1-012 | W1-010 | SIM-006 |
| Calculations: `ratetable.define`, `raterow.set`, `calculation.*` | CAL-003, CAL-007 | CAL-009, CAL-010 | CAL-011 | W2-011 | CAL-007 |
| History: `event.reverse`, `approval.approve`, `approval.reject` | EVT-011, GAT-017 | EVT-013, GAT-013, GAT-019 | W1-012 | EVT-013 | SIM-006 |
| Reads: `record.get`, `event.list`, `audit.verify`, `commands`, `describe` | KER-010, EVT-015, EVT-018, CLI-016, CLI-011 | EVT-016, ACC-019 | Not a write | Not a write | Not a write |

### 9.3 Every state and every move

| Diagram of the design | Allowed moves | Forbidden moves |
|---|---|---|
| A command (section 10.1) | GAT-002, GAT-012, GAT-017, EVT-011 | GAT-003, GAT-020, KER-003, GAT-018, GAT-019, GAT-013 |
| A master record (10.2) | KER-010, KER-027 | KER-032 |
| A field definition (10.3) | DIC-001, DIC-002 | DIC-003, DIC-009 |
| A credential (10.4) | ACC-016 | ACC-003, ACC-023 |
| A hold (10.5) | KER-013, KER-014 | KER-019, KER-020, KER-021 |
| An organisation unit (10.6) | ORG-004, ORG-005 | ORG-006, ORG-013 |

### 9.4 Counts

| Area | Cases | Area | Cases |
|---|---|---|---|
| BLD | 12 | ORG | 12 |
| RUN | 10 | GAT | 24 |
| SIM | 9 | CLI | 16 |
| KER | 32 | DIC | 11 |
| EVT | 17 | EXP | 16 |
| ACC | 24 | RUL | 14 |
| CAL | 15 | JOB, BYP, OPS | 19 |
| DEP, EXT | 3 | W1, W2 | 6 |

The document holds 239 cases by id (six added for decision 0009 on 4 December 2026). The case file format adds 14 unit tests of its own.

## 10. Design points settled while writing these cases

Writing the cases, building the two worlds, and planning the first milestone that touches the database, showed ten
places where the design did not yet say what must happen, or said it in the words of one trade. Each is now stated in the design (`../phase-0-foundation.md`, section 5):

| Point | Settled as | Case |
|---|---|---|
| Whether input is checked before permission | Permission to run the command is checked first; a caller who may not run it learns nothing about its input | GAT-020 |
| Whether a repeated key returns its result to anyone | Only to the same actor; another actor gets a conflict | GAT-021 |
| Whether a reversed command still counts toward a daily limit | It does | ACC-002 |
| What a refusal names when two rules refuse | Both, the stricter layer first | RUL-009 |
| What happens when a rule or a calculation cannot be evaluated | It never allows: the command is refused | RUL-011, EXP-012 |
| How a follow-up effect runs | After the commit, once, as its own command with its own event that names the first as its cause | RUL-014 |
| What `tql apply -f` does on a bad line | It carries on and reports every line; the exit code is the worst outcome; `--stop-on-error` stops | CLI-018 |
| What happens to a field's old name | It is refused, with a pointer to the new name | DIC-009 |
| What the kernel's rule against going below zero is called | `account.no-negative`. It was first named after stock; but the kernel knows no trade, and the same rule refuses taking more leave than is left. Found while building the goods-free world | KER-005, SIM-009 |
| Which kernel function first writes an account, an item or a party | An eighth, `kernel.add_record`. The seven named before could change a master record but none could create one. Found while planning M1 (`../m1-walking-skeleton.md`) | KER-009, KER-031, W1-001 |

## 11. When the phase is done

1. Every case of this document exists as a file or a named test, and passes.
2. Every work package has its verification reports, with the failing run before the code and the passing run after.
3. The worlds W1-010 and W2-010 equal their answer keys at every day end, on a fresh database, twice.
4. The budgets of OPS-002 are measured and recorded, met or not; one that is not met is a decision for the founder.
5. The exit test of the phase holds: invariant tests pass; no write path exists outside the gate; the simulator's
   phase-0 scenarios run end to end through `tql` and match the answer key.
