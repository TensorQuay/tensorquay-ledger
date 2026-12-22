# Verification report: M8, fix: a follow-up rule runs once in a chain, and what the first end-to-end run found

| | |
|---|---|
| Milestone | M8 |
| Task | Faults of the first run of a whole shop on a real install, through `tql` alone: the plan of a profile, follow-up rules, reads asked through a query, what `describe` leaves out, and a restore on a new machine |
| Cases | The tests below |
| Date | 22 December 2026 |
| Base | `6909ac1` (main, where a command lands merged) |
| Verdict | **Done.** Each fault was shown first on the sources before the change. Every break was caught: 14 new, 6 older. The whole check passes. What is still open is under "Not done" |

## What was wrong

1. **Anyone signed in, with any role or none, could read what a profile would change here,** by asking for its dry run:
   which records exist and which are missing. The permission was asked only when it was applied. Nothing could be changed
   that way.
2. **A follow-up rule could set itself off for ever.** A rule whose follow-up is a command the rule itself matches asked
   for the next one at every round of the job. With `journal.post` it posted money every fifteen seconds. The same went
   round through a recheck, through two rules that name each other, and through the closing of a refused follow-up.
3. **A follow-up that another rule held could never run.** It was closed as refused at once, and its approval was refused.
4. **A read that takes named texts could not be asked** through `tql` or a query: `raterow.find`. A text with a comma
   would have been cut in two.
5. **`describe` left out what a command cannot do without:** that a reason is needed, and inputs that are needed though
   not required one by one. Its own example was refused.
6. **`scripts/restore` stopped in a fresh clone,** which is where one restores: nothing made the `.dev` folder it writes
   to. `scripts/bench` had the same fault.

## What was changed

- **A follow-up carries its chain,** the rules that led to it (migration 0073), and no rule is asked twice in one chain. A
  recheck still runs, as derived values must be right, and hands the chain on. So does the closing of a refused one. Rows
  of before end too.
- **A held follow-up is `held`** until its request is decided, then done or refused. Approved, it runs by the rule's own
  permission and in its chain, whoever approves it.
- **`rule.set` and a pack's plan warn** of a rule whose follow-up it matches itself.
- **The permission is asked before the input is read,** for `profile.apply`, `import.preview` and `import.apply` too. A dry
  run is refused as its commit is, for every command.
- **A query's inputs are read by their kind,** each kind named, so that a new one does not compile until somebody decides
  how it is read. Named texts, texts and records go as JSON.
- **`describe` says whether a reason is required,** and an example shows everything without which it would be refused.
- **`.dev` is made** by the two scripts, readable by its owner only.

## What a business may notice

- A rule that matches its own follow-up now acts once for each thing a person or an agent does, not again and again.
- Follow-ups that a rule holds appear as requests that can be approved, and open no task as refused.
- `describe` answers one field more for a command, `reason`; the examples of `account.add`, `journal.post`, `rule.set`
  and `import.upload` are longer.

## What it must do

| Promise | Tests |
|---|---|
| a rule that matches its own follow-up runs once, and it is said when it is set | `a_rule_that_matches_its_own_follow_up_runs_once` (`ledger-gate`, `follow_ups`), `a_follow_up_does_not_set_itself_off_again` (`ledgerd`, `follow_ups`) |
| a chain of rules runs to its end; a ring ends | `a_chain_runs_to_its_end_and_a_ring_ends` |
| through a recheck too, and the value is right | `a_rule_does_not_feed_itself_through_a_recheck` (`recheck`) |
| a refused follow-up begins no new one | `a_refused_follow_up_begins_no_new_one` |
| a held one keeps its chain, approved or rejected | `a_held_follow_up_keeps_its_chain_when_it_is_approved` |
| a row of before ends too | `a_follow_up_of_before_ends_too` |
| a dry run is refused as its commit is, for every command | `a_dry_run_is_refused_as_its_commit_is` (`ledgerd`, `contract_by_tql`) |
| what is sent is read for who may send it | `what_is_sent_is_read_for_who_may_send_it` |
| every read takes every input it names, through `tql` | `every_read_takes_every_input_it_names`, `a_rate_row_is_found_by_its_keys` |
| no command's example lacks an input | `every_example_is_whole` |
| a needed reason is said | `a_command_that_needs_a_reason_says_so` |
| a restore works in a fresh clone; every script makes the folder it writes to | `scripts/tests/tools_test.sh` |

## Run it again

```
scripts/capped cargo build -p tql -p ledgerd     # the tests run the tql that is built
scripts/capped cargo test -p ledger-gate --test follow_ups --test recheck
scripts/capped cargo test -p ledgerd --test follow_ups --test contract_by_tql
verification/M8/fix-e2e-1-mutations.sh           # exits 1 when every break is caught
scripts/check
```

## Red and green

| Run | Evidence | What it shows |
|---|---|---|
| Red | `evidence/fix-e2e-1.red.log` | on main's sources, without migration 0073: 13 tests fail, 5 in `follow_ups` and 1 in `recheck` (`ledger-gate`), 6 in `contract_by_tql` and 1 in `follow_ups` (`ledgerd`); `a_follow_up_of_before_ends_too` fails for the column that is not there, the others each for its fault |
| Green | `evidence/fix-e2e-1.green.log` | 129 tests: follow-ups, rechecks, jobs, rules, imports, packs, profiles, serve, `tql`, MCP, the schema, migrate and modules; and 73 checks of the scripts |
| Breaks | `evidence/fix-e2e-1-mutations.red.log` | 14 of 14 caught; the tests pass again after them |
| Older breaks whose text moved | `evidence/fix-e2e-1-M4-T8-tql.red.log`, `fix-e2e-1-M5-T7-follow-ups.red.log`, `fix-e2e-1-M2-T7-feed.red.log` | 2, 3 and 1, each run alone by the scripts' new `ONLY`, all caught |
| The whole check | `evidence/fix-e2e-1-workspace.green.log` | `check: all passed`, on main: 1,611 tests pass, none fails, 1 is ignored; 2,183 break anchors, each on one line |

The restore's fault was shown by hand: main's script, run in a copy with nothing beside what git has, stops at
`.dev/fresh-one.env: No such file or directory`.

## Not done

- **A module's job that reads the feed** (`stock.low`) can run a command that a rule matches. It needs a change of stock
  each time, so it is no loop by itself.
- **`every_example_is_whole` asks only whether an input is missing,** not whether the example would succeed: its codes
  are made up.
