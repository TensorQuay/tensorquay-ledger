# Verification report: M8: a list of what waits for approval

| | |
|---|---|
| Milestone | M8 |
| Task | A person sees what waits for them, without being told a number |
| Cases | the tests below (`crates/ledger-gate/tests/approval_list.rs`, `crates/ledgerd/tests/approval_page.rs`, `crates/ledgerd/tests/notes_commands.rs`) |
| Date | 24 December 2026 |
| Base | `ee99ccd` (main, the audit chain covers the event and the books it wrote) |
| Verdict | **Done.** Red first on main's sources, every break caught, the whole check passes |

## What was wrong

1. **Nothing listed what waits.** A person learned of a request only from who had asked for it; after seven days it expired.
2. **The approval page told the right person that it wasn't theirs.** It went by the approvers noted when the request was made. Somebody
   given the role since could approve with `tql`, and read on the page "You are not among the people who may decide".
3. **Inputs that can't be counted looked like a database that is away.** Who has a limit on quantities, and approved a request with a
   quantity that is no number (an earlier version may have taken one), read "the record could not be read". It is a no, and says so now.
4. **A request whose command this version doesn't know could only be taken back by whose it was.** Nobody else could end it.
5. **Two commands in the notes didn't exist:** `tql event list --command`, for the erasures to repeat after an older backup, and `tql explain`.

## What was changed (registry m8.13, no migration)

- **`approval.list {status?, limit?, cursor?}`:** what waits, the first to expire on top, or what ended with a status. Each line: the
  command, who asked and for whom, the rules that hold it in words, the day when it isn't today, when it expires, the link.
- **One rule for both reads.** It holds what `approval.get` answers the same person or agent, by the same function.
- **`yours` is the gate's own answer to an approval,** by the function the approval itself asks: roles, units and limits as they are now.
- **No input, no reason and no customer's name:** those are `approval.get`'s.
- **An agent** never has `yours`. It has `your_person`, for what its person may decide, and always the note that it may not see all.
- **`waiting`** in `status.get` and `business.describe`: how many are yours to decide. It stops at ten. The status looks at the first
  thirty to expire, the description at a thousand; what wasn't looked at is said (`waiting_or_more`), never passed over.
- **A request of an unknown command** says so in the list and on the page, hides nothing else, and can be rejected.
- **The page** goes by who may decide now. One that ended is shown to whose it was, the approvers noted with it, and who decided it.
- **The commands in the notes are a test now:** each `tql` line of README, CONTRIBUTING, the documents and the agent's skill.
- OPERATING.md also says what a history cut off at its end looks like, with a test.

## What it must do

| Promise | Tests |
|---|---|
| for everybody and every request: in the list if and only if `approval.get` answers | `the_list_holds_what_approval_get_answers` |
| `yours` if and only if a dry run of the approval goes through | `yours_is_what_the_gate_would_say`, `a_role_given_or_taken_later_counts` |
| nothing of the inputs in it | `the_list_gives_no_input_away` |
| the order, the pages, one past its time, an invented cursor | `the_first_to_expire_is_on_top_and_a_page_goes_on` |
| an agent says what waits for its person, and gives nothing away | `an_agent_says_what_waits_for_its_person`, `an_agent_gives_away_no_request_it_may_not_see` |
| the numbers, and what wasn't looked at | `status_and_describe_say_how_many_wait`, `what_was_not_looked_at_is_not_called_nothing`, `the_status_looks_at_the_first_and_the_description_at_all` |
| one request nobody can judge hides no other | `a_request_of_an_unknown_command_hides_nothing_and_can_be_ended`, `inputs_that_cannot_be_counted_are_a_no` |
| the page | `one_made_a_manager_since_decides_on_the_page`, `one_past_its_time_is_still_shown_to_its_approver`, `one_who_finds_the_request_and_may_not_decide_it_is_told_so`, `one_of_an_unknown_command_is_rejected_on_the_page` |
| the notes | `every_command_of_the_notes_is_there_with_its_options` |

## How long the status takes

`status.get` with more requests waiting, a release build, median of 50, when it still looked at a thousand:

| | 0 | 10 | 100 | 1,000 |
|---|---|---|---|---|
| who finds each and is over a limit of their own on each | 2.3 ms | 6.5 ms | 43.9 ms | 450 ms |
| a manager of one shop | 1.1 ms | 2.4 ms | 10.6 ms | 128 ms |
| the owner | 1.6 ms | 2.3 ms | 3.6 ms | 8.7 ms |

It is asked often, so it stops at thirty. `what_the_status_costs` measures it (`cargo test --release -p ledger-gate --test approval_list
-- --ignored --nocapture`).

## Not done

- **A list on the page after sign-in,** for the phone. A sign-in there is for one request and one decision.
- **Amounts in the list.** `approval get` gives them.
- **That an approval will go through.** `yours` says that you may decide; the held command runs again on the state as it is then.

## Red and green

| Run | Evidence | What it shows |
|---|---|---|
| Red | `evidence/approval-list.red.log` | on main's sources and notes: 15 tests fail |
| Green | `evidence/approval-list.green.log` | 1,201 tests: every test of the gate, the service and `tql` |
| Breaks | `evidence/approval-list-breaks.red.log`, `-again.red.log` | 30 of 32 caught in the first series. For the two others the tests were at fault, not the code: the agent that tried to reject had no right to it and was stopped before the check, and the page of a request past its time was never opened again. Both sharpened, both caught then. One break more came with the older ones, below: `-ended.red.log`, 33 of 33 in all |
| Older breaks | `evidence/approval-list-older-1.red.log` to `-11.red.log`, `-7-again.red.log` | 70 of 70 caught, one of them at the second run: those aimed at the functions this change moved or touched. Whole: `M8/H1-own-requests`, `M8/fix-reach-3`, `M8/H3-refused-press`, `M8/H4-dry-run-decisions`; of seven others only those. The one missed at first (`M7/T10b-page`, anyone signed in sees the request): that line now answers only for a request that ended, and no test opened one as somebody it isn't for. The test does now; a new break does the same to a request that waits. The code was right |
| The whole check | `evidence/approval-list-workspace.green.log` | `check: all passed`, on main: 1,766 tests pass, none fails, 4 is ignored; 2,511 break anchors, each on one line |

## Run it again

```
scripts/capped cargo build -p tql -p ledgerd     # the tests run the programs that are built
scripts/capped cargo test -p ledger-gate --test approval_list
scripts/capped cargo test -p ledgerd --test approval_page --test notes_commands
verification/M8/approval-list-mutations.sh       # exits 1 when every break is caught
scripts/check
```
