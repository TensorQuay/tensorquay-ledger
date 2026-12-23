# Verification report: M8: erased means erased

| | |
|---|---|
| Milestone | M8 |
| Task | What the first end-to-end run showed: a person who was erased could still be found in the database |
| Cases | the tests below (`crates/ledgerd/tests/erased.rs`) |
| Date | 23 December 2026 |
| Base | `1155fdf` (main, the README's first steps) |
| Verdict | **Done.** The faults were shown first on the sources before the change. Every break was caught: 54 new, 183 older. The whole check passes. What an erasure can't reach is under "What stays" |

## What was wrong

1. **An erased person was still there.** `party.redact` blanked the party itself. The name, phone and e-mail stayed in the rows of the
   file they were imported with, the file's name, requests held for approval and their reasons, follow-ups of rules, refusals kept under
   their keys, tasks, and the reasons of events.
2. **An erased party could be given a name again,** by `party.update` or by a file.
3. **An imported file's rows were kept for ever.**
4. **The skill taught a reversal that is refused:** `event reverse --event <event id>`. The command takes the event's key.

## What was changed

- **`party.redact` blanks what the person was known by wherever it stands.** A phone is found by its digits, however it is written, and
  never inside a longer number or an amount. What names them is under "The rule". A request or a follow-up that still waits and names them
  is closed.
- **The reason of an event that names them goes, whole.** The audit chain does not cover the reason, so it still verifies. The event of
  the erasure says which events, by number. Nothing else of an event can be changed, and the reason only by an erasure.
- **The answer counts what was blanked and says what stays.** The erasure's own reason and key are refused when they name the person.
- **An erased party stays erased** (`party.redacted`). Who comes back is a new party.
- **A file's rows go when they are done:** a row when it is applied, the others when the file is applied whole, cancelled or closed.
  `import.close` ends a file partly applied and says what is left undone. The nightly job `clear-imports` ends a file that nobody has
  touched for 30 days. The upgrade deletes the rows of the files that are over.
- **An upload's event no longer keeps the file's name.**
- **A phone or an e-mail in a reason or a key is warned of:** the history is for ever.
- Core migration 0080, one of the customers module, registry m8.10.

## The rule

| What | Names them wherever it stands | Otherwise |
|---|---|---|
| A phone, an e-mail | when no other party holds it, in any version | beside something that does, or their code |
| A personal field written as text | with an `@` or five digits in it, not a day or an amount, and held by no other party | the same |
| A personal field that is a day, a number, a choice or a flag | never | the same |
| A name, a note, a proof of consent | never | the same |

Parties merged into the person are not another party. The first version counted every personal text of six characters or more as the
person's. The review tried it: erasing a customer who lives in Singapore emptied the reason "courier to Singapore office", and erasing
another refused the waiting request of a third who lives there. Both are tests now, and failed on that version first.

## What stays

- **What the chain covers:** an event's key, inputs and result, and a party's code. The answer lists them. The name of a file uploaded
  before this change is in the inputs of its upload.
- **A name alone in a sentence,** with nothing beside it that is surely theirs, is not found. Nor is the phone of a couple, once one of them is erased.
- **What was erased before this version** is no longer known, so nothing can look for it. `docs/OPERATING.md` says where to look.
- **Backups made before the erasure.** `docs/OPERATING.md` says how to erase again after one is brought back.
- The service's own log was searched after a whole end-to-end run: no customer and no key was in it.

## What a business may notice

- The upgrade deletes the rows of files that are applied or cancelled. That can't be undone: back up first, as for every upgrade.
- A batch applied before is described without samples of its values.
- An order's number of eight digits that begins like a phone's is warned of too, in a reason or a key. It is only a warning.
- A refusal kept under a key that holds the person's phone is forgotten: the same request sent again is judged anew.

## What it must do

| Promise | Tests (`erased`) |
|---|---|
| what many share names nobody; what is theirs alone is found | `a_personal_field_names_nobody_by_itself`, `a_member_s_number_is_found_everywhere`, `a_day_or_an_amount_names_nobody`, `a_shared_phone_still_belongs_to_the_other` |
| a dry run shows what the erasure will do | `a_dry_run_shows_what_an_erasure_will_do` |
| a name is found with any blanks in it | `a_name_is_found_with_any_blanks_between_its_words` |
| nothing is left of who is erased, in any table | `nothing_of_an_erased_person_is_left`, `the_search_finds_a_word_wherever_it_stands` |
| another person of the same name keeps everything; digits are not a phone inside another number | `another_person_of_the_same_name_keeps_everything` |
| what stays is said | `what_must_stay_is_said`, `the_events_are_named_to_who_holds_personal` |
| erased stays erased | `an_erased_party_stays_erased` |
| an erasure opens nothing else | `an_erasure_opens_nothing_else` |
| a file's rows go | `a_file_partly_applied_is_answered_without_its_rows`, `a_file_nobody_finished_goes_after_thirty_days`, `the_files_of_before_lose_their_rows_too` |
| what a refusal quotes | `a_refusal_keeps_what_it_quotes` |
| the examples run | `the_examples_of_the_architecture_run` (`shop_from_nothing`) |

`a_refusal_keeps_what_it_quotes` passes on main too: `party.add` and `customer.add` refuse only a code that is taken, and quote the code.
A business's own rule does quote what was given; that is in the first test.

## How long it takes

With 100,000 rows of an open file, 50,000 requests, 100,000 events and 50,000 customers: 0.5 to 0.7 s, during which the business's other commands wait.
`how_long_an_erasure_takes` measures it (`cargo test -p ledgerd --test erased -- --ignored --nocapture`).

## Run it again

```
scripts/capped cargo build -p tql -p ledgerd     # the tests run the programs that are built
scripts/capped cargo test -p ledgerd --test erased
verification/M8/erased-mutations.sh              # exits 1 when every break is caught
scripts/check
```

## Red and green

| Run | Evidence | What it shows |
|---|---|---|
| Red | `evidence/fix-erase.red.log` | on main's sources, migrations and architecture document: 16 tests fail: `a_day_or_an_amount_names_nobody`, `a_dry_run_shows_what_an_erasure_will_do`, `a_file_nobody_finished_goes_after_thirty_days`, `a_file_partly_applied_is_answered_without_its_rows`, `a_member_s_number_is_found_everywhere`, `a_name_is_found_with_any_blanks_between_its_words`, `a_personal_field_names_nobody_by_itself`, `a_shared_phone_still_belongs_to_the_other`, `an_erased_party_stays_erased`, `an_erasure_opens_nothing_else`, `another_person_of_the_same_name_keeps_everything`, `nothing_of_an_erased_person_is_left`, `the_events_are_named_to_who_holds_personal`, `the_examples_of_the_architecture_run`, `the_files_of_before_lose_their_rows_too`, `what_must_stay_is_said` |
| Green | `evidence/fix-erase.green.log` | 1,429 tests: every test of the service, the gate, the kernel, `ledger-control` and `ledger-sim` |
| Breaks | `evidence/fix-erase-breaks.red.log` | 54 of 54 caught |
| Older breaks | `evidence/fix-erase-older-1.red.log` to `-10.red.log` | the breaks of the functions that 0080 replaces, moved to it, and of the texts that changed: 183, all caught |
| A test put right | `evidence/fix-erase-own-day.red.log` | `the_business_described_says_its_own_day`, of the agents' sales, failed on sound code between 11:00 and 12:00 UTC: its two zones had the same date then. It made two of the older series unclean; they, and a third that had crossed that hour, were run again after it. The choice of the zones is now checked for all 24 hours |
| The whole check | `evidence/fix-erase-workspace.green.log` | `check: all passed`, on main: 1,719 tests pass, none fails, 2 is ignored; 2,397 break anchors, each on one line |

## Not done

- **The digest of the inputs of `party.add` is a plain one,** over the name, phone and e-mail too. Who holds the database can try out whether
  somebody was a customer. It gets a salt of its own with the audit chain's next form.
- **The audit check doesn't notice a reason that is emptied by hand,** directly in the database. That is in the known issues; its fix is next.
- **A file of tomorrow that holds the erased person makes a new party.** The platform still has them; nothing we keep could tell.
- **A phone already known, or an e-mail that is none, is taken** by `party.add` and `customer.add`. Seen here, not changed.
