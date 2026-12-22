# Verification report: M8, fix: one approval settles every rule that held a command, and a stopped agent stays stopped

| | |
|---|---|
| Milestone | M8 |
| Task | Requests for approval: two rules on one command, an agent that was stopped, an effect the program does not know, and taking one's own request back (design `docs/design/m4-gate-tql.md`, section 6) |
| Cases | The tests below; GAT-029 extended |
| Date | 22 December 2026 |
| Base | `78e90ac` (main, the backup's mode merged) |
| Verdict | **Done.** Each fault was shown first on the sources before the change. Every break was caught: 21 new, 19 older. The whole check passes. What is still open is under "Not done" |

## What was wrong

1. **What an agent had asked for still ran after it was stopped,** or after its person was. `actor.disable` stopped them from
   asking for more; a request already waiting could still be approved, and was then recorded in their name.
2. **A command that two rules hold could not be approved.** The request named the first rule only. Its approval set that rule
   aside and met the second: the request was closed, and the command had to be sent again, to end the same way. A sale of
   yesterday with a large discount is one: two rules of the sales pack hold it.
3. **A rule whose effect the program does not know let the command through.** Only a newer version, or a hand in the
   database, could make one.
4. **Nobody could take back what they, or their own agent, had asked for,** without the right to decide on requests.

## What was changed

- **A request keeps every rule that held it** (migration 0074), and one approval settles them all. The answer, `approval.get`
  and the approval page name each. It waits for the shortest of their waits. Requests made before keep their one rule.
- **A rule that holds the command only since** is not settled by an approval that never saw it. The request goes on waiting,
  now with that rule named too, and the page shows it again in the same session.
- **An approval is refused, `approval.asker-disabled`,** when the agent or the person it was asked for no longer acts here. A
  rejection is always possible. `actor.disable` and `credential.revoke` say how many requests still wait.
- **An effect the program does not know holds** the command for a person.
- **Whose request it is may take it back:** the person an agent asked for, and whoever asked; an agent only what it asked
  itself. It is `approval.reject`; the answer, the request and the page say that it was withdrawn, and by whom. To approve
  stays closed to both.

## What a business may notice

- A command held by two rules lists both, and needs one approval instead of none that worked.
- An approval that finds a new rule still answers "needs approval" (exit code 3), but the request is still there to decide.
- After an agent is stopped, its waiting requests can only be rejected.
- A key that is revoked leaves its agent active: what it asked for can still be decided. The answer says how many wait.

## What it must do

| Promise | Tests |
|---|---|
| one approval settles two rules, threshold and expression, and waits the shorter wait | `two_approval_rules_one_approval` (`ledger-gate`, `approvals`), `yesterday_s_sale_with_a_large_discount_is_approved_once` (`sales`) |
| a rule since then keeps it waiting | `a_rule_that_holds_since_keeps_the_request_waiting` |
| a stopped agent's request is not run, nor a stopped person's | `a_disabled_agent_s_request_is_not_run` |
| what still waits is said | `a_revoked_key_says_what_still_waits` |
| an unknown effect holds | `an_unknown_effect_holds` |
| one's own request is withdrawn, an agent's only by itself or its person | `one_s_own_request_is_withdrawn`, `an_agent_withdraws_only_what_it_asked`, `gat_029_to_read_it_is_not_to_decide_it` (`own_requests`) |
| requests of before | `requests_of_before_keep_their_rule` |
| the page | `the_page_names_every_rule_that_holds_it`, `a_new_rule_is_read_and_then_approved_in_the_same_session`, `after_a_new_rule_the_same_session_may_reject`, `a_page_read_before_a_rule_was_added_does_not_approve_it`, `the_agents_person_withdraws_on_the_page` (`approval_page`) |

## Run it again

```
scripts/capped cargo test -p ledger-gate --test approvals --test own_requests
scripts/capped cargo test -p ledgerd --test approval_page --test sales
verification/M8/fix-held-by-two-mutations.sh     # exits 1 when every break is caught
scripts/check
```

## Red and green

| Run | Evidence | What it shows |
|---|---|---|
| Red | `evidence/fix-held-by-two.red.log` | on main's sources, without migration 0074: 13 tests fail. The stopped agent's request ran and its 600.00 were recorded; an approval of a command held by two rules answered "needs approval" again. `an_agent_withdraws_only_what_it_asked` passes: it keeps what was right |
| Green | `evidence/fix-held-by-two.green.log` | 741 tests: every test of the gate and of the rules; and of the service the approval page, sales, refunds, stock, serve, MCP, the agent, follow-ups, rechecks, the reach, the schema, migrate and modules |
| Breaks | `evidence/fix-held-by-two-mutations.red.log` | 21 of 21 caught; the tests pass again after them |
| Older breaks whose text moved | `evidence/fix-held-by-two-M4-T4-rules.red.log`, `fix-held-by-two-M4-T5-T6.red.log`, `fix-held-by-two-other-older.red.log` | 7, 6 and 6, run alone by `ONLY` and on fewer tests by `TESTS`, both new in those scripts, all caught |
| The whole check | `evidence/fix-held-by-two-workspace.green.log` | `check: all passed`, on main: 1,626 tests pass, none fails, 1 is ignored; 2,208 break anchors, each on one line |

`gat_029_to_read_it_is_not_to_decide_it` was changed: it held that whoever asked may not reject. They may now, and it is
said to be a withdrawal; that they may not approve is still what it holds.

## Not done

- **An amount limit on a role does nothing on a shop's commands** (found on 22 December, a fix of its own). It is in
  `docs/KNOWN-ISSUES.md` with a rule to set in its place, tried on the built program: with the limit a sale of 590.00 was
  recorded; with the rule 100.00 passes, 100.01 is refused, and so is 118.00 paid in two ways.
- **The table keeps `rejected` for a request that was withdrawn;** who withdrew it is told from the event. A status of its own
  would change every reader of it.
- **A permission to approve scoped `own`** still reaches every unit (named in `fix-reach-3.md`).
