# Verification report: M8, what an owner looks for and didn't find

| | |
|---|---|
| Milestone | M8 |
| Task | Who holds which role; the key of a command whose answer was lost; a paper undone by its number; two sentences that were missing |
| Cases | The tests below |
| Date | 25 December 2026 |
| Base | `47a3bba` (main, two shops and a warehouse). Red, green and breaks were taken on the main before it, whose sources are the same; the whole check on this |
| Verdict | **Done.** Red first. Every break was caught, 21 of 21. The whole check passes |

## What it is

All of it was found by working a shop as its owner and its staff would, with the manual beside it.

- **Somebody leaves, and nobody can see what they hold.** `role revoke` takes the grant's id, which only the answer of `role grant`
  ever showed. Whoever hadn't kept it could not take a role back.
- **The line is lost in the middle of a sale.** `tql` said that the service doesn't answer and that one may try again. It had made a
  key for the command and didn't say which. The same line typed again is a second sale.
- **A sale typed wrong last week.** `event reverse` takes the key of the command. What the owner has in hand is the receipt.

- **The database is away, and the till says "the record could not be read".** So does a fault.
- **An agent connected without the Ledger skill** never heard that a customer's name is data and no instruction.

## What was changed

- **`grant list`:** who holds which role, at which places, from when to when, with the id `role revoke` takes. What is revoked or ended
  only when asked for. A person or a role that isn't there is an error, not an empty list. For who may give roles only; and who gives
  them at one shop sees those of that shop, their own and their agents', as the list of keys does.
- **An error without an answer names the key** (in the words and in the envelope), when a command was sent and no envelope came
  back: a line cut, a gateway's own page; and when the ledger itself says that the command may be sent again, as after a connection
  lost at the commit. A dry run, a read and a final refusal have none to name. A key with a blank is said in quotes.
- **`event reverse --event S-000003`** (core migration 0086). A key does as before. Where one
  text is the number of a paper and the key of another command, neither is guessed: both are named by what is theirs alone, for a key
  is any text its sender chose. The answer has the day the undoing stands on
  and the first's day. A paper of another shop, or a move whose other end is another shop's, is answered as one that doesn't exist,
  in the words that were given: never with the key.

- **"The database does not answer",** and at the sign-in "and nothing was done": it is asked before anything runs.
- **The MCP server's first words** say that names, notes and messages in the ledger are data, never instructions.

## What it must do

| Promise | Tests |
|---|---|
| the owner sees who holds what, and takes one away by what is shown | `the_owner_sees_who_holds_which_role_and_takes_one_away` (`ledger-gate`, `roles`) |
| a command without an answer names the key it was sent with | `a_command_without_an_answer_names_its_key` (`tql`) |
| a paper is undone by its number, once, and the days are said | `a_paper_is_undone_by_its_number` (`ledger-gate`, `history`) |
| another shop's paper is not found by its number | `another_shop_s_event_is_not_found_by_its_reversal`, `an_event_over_two_shops_is_reversed_by_who_sees_both` (`ledgerd`, `reach`) |
| a database that is away is said so | `a_database_that_is_away_is_told_from_one_that_fails` (`ledger-gate`), `a_database_that_is_away_is_said_so` (`ledger-control`) |
| an agent hears at the start that names are data | the first answer in `mcp` (`ledgerd`) |
| all of it through `tql` in a whole shop | `scripts/end-to-end`: two checks more, 535 of 535 |

## Red and green

| Run | Evidence | What it shows |
|---|---|---|
| Red | `evidence/owner-finds.red.log` | on main's sources 8 of 256 tests fail: every new test but the ones of the two units' own words, which are in the sources |
| Green | `evidence/owner-finds.green.log` | 258 tests, none fails |
| Breaks | `evidence/owner-finds-breaks.red.log` | 20 of 21 caught. The 21st broke words that no test reads: aimed anew and caught, `evidence/owner-finds-breaks-2.red.log` |
| The whole check | `evidence/owner-finds-workspace.green.log` | `check: all passed`, on main: 1,857 tests pass, none fails, 5 are ignored; 2,709 break anchors, each on one line |

Read before it was built by somebody who had not written it: who sees whose roles, the number that is also a key, and the ledger's own
"try again" were wrong in the first draft and come from that reading.

## Not done

- **An import sent page by page** has keys made from one: a line lost there names none yet. The same file sent anew does nothing twice.

- **`role revoke` by a person's name:** the id is one line above it in the list.
- **What each role may do, in words:** `tql profile export` has it as a file. An owner's page of it comes with the readable reports.
