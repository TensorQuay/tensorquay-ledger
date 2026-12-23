# Verification report: M8: a shop back from its backup in one command, and money read as money

| | |
|---|---|
| Milestone | M8 |
| Task | What the first end-to-end run found on a real install: the way back from a backup, and the approval page's amounts and times |
| Cases | The tests below |
| Date | 23 December 2026 |
| Base | `416abca` (main, the settings of a profile) |
| Verdict | **Done.** The page's faults were shown first on the sources before the change; the way back is new. Every break was caught: 9 new, and the 12 of the operator's script. The whole check passes. What is still open is under "Not done" |

## What was wrong

1. **No single command brought an install back from its backup.** `scripts/restore` puts the record into a database server of its own;
   nothing made a shop of it again.
2. **The approval page showed amounts in the smallest unit and times in UTC.** `amount_minor 123400` is S$1,234.00: who approves on a
   phone reads it over.
3. **A rule's bound was said with two decimals in every currency:** JPY 50000 read as 500.00.

## What was changed

- **`scripts/install --from-backup <file>`** restores the record beside whatever is there, brings it up to this version, verifies the
  chain of every event and every balance against its entries, gives the owner a new credential, and only then lets it take its place
  and serve. A stop anywhere before that leaves what was there as it was. A damaged file, a file that is no backup, a backup of a
  newer version and a shop somebody has worked in are refused, each in words.
- **The page's key** (`--page-key`) lets people approve with the app they have. Without it everybody enrols again, and it says who.
- **`--stolen`** ends every key and every enrolment from before, but the owner's new key; so does `credential reset-owner --stolen`
  on a shop that runs. The last lines of a restore say how many keys from before still work, whose, and that command.
- **`approval.get` says a request as a person reads it, beside what was sent:** an amount as money, in the places of its currency; a
  time by the shop's own clock; an account and an item by its name. The page and `tql --output table` show those words. What runs is
  what was sent. An amount whose currency nobody knows is not guessed at.
- **A rule's bound has the places of its currency.**
- **`scripts/tests/install_test.sh` knows that the registry's version names each module too.** It expected the core's alone and had
  failed there since the modules came; nobody had run it since.
- **Two breaks of M7's operator script prove what they say.** "The lost credential keeps working" had counted as caught because the
  broken code did not build, in M7's evidence too; it builds now and a test fails, and a break that doesn't build counts as not run.
  "The caller's own credential file is taken" was no longer told from a refusal further in: the test asks for the script's own words.

## What it must do

| Promise | Tests |
|---|---|
| a shop lost comes back in one command, with every event, and work goes on; a damaged, a foreign, a changed and a newer backup change nothing | `scripts/tests/install_from_backup_test.sh` |
| a request says money and time as a person does, on the page and in the table; a currency nobody knows is not guessed | `a_request_says_money_and_time_as_a_person_does` (`approval_page`) |
| every decimal a command takes is known as money or as goods, a new one too | `every_decimal_input_is_money_or_goods` (`approval_page`) |
| after a theft no key from before works | `init` |
| a bound, and an amount, in the places of their currency | `a_bound_has_its_currency_s_places`, `an_amount_read_aloud` (`ledger-control`) |
| the page on a phone, in a real browser: no wider than the screen, the owner signs in and approves | `verification/M8/fix-e2e-3-page.sh` |

## Run it again

```
scripts/capped cargo build -p tql -p ledgerd     # the tests run the tql that is built
scripts/capped cargo test -p ledgerd --test approval_page --test init
scripts/tests/install_from_backup_test.sh        # an install of its own, taken down at the end
verification/M8/fix-e2e-3-page.sh                # needs Chrome
verification/M8/fix-e2e-3-mutations.sh           # exits 1 when every break is caught
scripts/check
```

## Red and green

| Run | Evidence | What it shows |
|---|---|---|
| Red | `evidence/fix-e2e-3.red.log` | on main's sources: 2 tests fail: `a_request_says_money_and_time_as_a_person_does`, `init_writes_the_owners_first_credential_to_a_file_of_its_own_and_never_prints_it`. Main's install has no `--from-backup`, so the way back has no red; and `every_decimal_input_is_money_or_goods` is left out here, as it reads a list main doesn't have and the file would not compile |
| Green | `evidence/fix-e2e-3.green.log` | 675 tests: the page, the owner's credential, approvals, the service, and every test of the gate and of `ledger-control`; and the operator's tools |
| The way back | `evidence/fix-e2e-3-back.green.log` | 31 checks pass, on an install of its own |
| The install | `evidence/fix-e2e-3-install.green.log` | 90 checks pass: the install as it was |
| The page in Chrome, 360 px wide | `evidence/fix-e2e-3-page.green.log`, `evidence/fix-e2e-3-page.png` | 9 checks pass, and the picture |
| Breaks | `evidence/fix-e2e-3-mutations.red.log` | 9 of 9 caught; the tests pass again after them |
| The breaks of the operator's script, two of them with new text | `evidence/fix-e2e-3-older.red.log` | `verification/M7/T11a-operator-mutations.sh`, 12 of 12 caught |
| The whole check | `evidence/fix-e2e-3-workspace.green.log` | `check: all passed`, on main: 1,656 tests pass, none fails, 1 is ignored; 2,263 break anchors, each on one line |

## Not done

- **A backup is not encrypted.** `scripts/backup` writes it for its owner only; encrypting it is a task of its own.
- **A wide table on the page scrolls sideways** on a phone: the last columns of a request's lines are out of sight until then.
- **`signin.revoke` leaves a page that is open signed in** for up to its ten minutes. `--stolen` ends those too; `signin.revoke` will, with
  the work on keys.
- **The words of a refusal on the command line** still give an amount in the smallest unit where a request is held.
- The known issues lose the lines on the approval page and on the way back from a backup, and gain one: a pack stays once one of its
  settings has been set.
