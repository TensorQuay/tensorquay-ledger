# Verification report: M8, fix: whoever the set-up puts at the till sells, and touches no journal

| | |
|---|---|
| Milestone | M8 |
| Task | A fix: the guided set-up offers the core's role `staff` for the till, and makes no role of its own |
| Cases | The tests below |
| Date | 25 December 2026 |
| Base | `c2cd86f` (main, who holds a key) |
| Verdict | **Done.** Shown on the sources before the change. Every break was caught, 7 of 7. The whole check passes |

## What it is

**The set-up told the owner to give whoever stands at the till the role `cashier`, a role it made itself.** It was made before
there were sales. With the shop's packs installed, somebody who held it

- could not record a sale: the packs give selling to `staff`;
- could post any money journal that names their shop, without approval and without a task for the owner: money out of the drawer;
- could read the balance of every account that belongs to no shop, wages too.

Found by working a shop as a new owner would, with the set-up's own words. No test had asked what the role is for.
The change was then read by somebody who had not made it: the test of the old key and the words for a shop without the pack of
sales come from there.

## What was changed

- **The set-up offers `manager` and `staff`,** both the core's own, and makes no role and no permission. Its last words give the
  command for each: `staff` at the place, once the pack of sales is there; `manager` in the whole business, or of one place.
- **An answers file of before is the same answers.** `cashier` is read as `staff`, and the digest goes on with the old word: a
  file already applied, with the old word, the new one or none, opens its money once. The digest that must stay was made by the
  version before this change.
- **A role already made is not touched.** `docs/OPERATING.md`, "Upgrading", says what it can do and how to change it.

## What it must do

| Promise | Tests |
|---|---|
| who the set-up puts at the till sells, posts no journal, reads no balance and no entry | `who_the_set_up_puts_at_the_till_sells_and_touches_no_journal` (`ledgerd`, `shop_from_nothing`) |
| a business of before keeps its role and its people, and its money is opened once | `a_role_of_before_stays_and_none_is_made` (the same) |
| answers applied by the version before are applied again, for what a pack adds | `answers_applied_by_the_version_before_are_applied_again` (the same) |
| old and new words are the same answers | `an_answers_file_of_before_is_the_same_answers` (`ledger-services`, `setup_answers`) |
| the profile of the set-up has no role and no permission; the last words name both roles | `setup_answers` |
| what the set-up offers is there in every business | `no_role_we_ship_sees_past_its_permissions_on_documents` (`ledgerd`, `shipped_roles`) |

## Red and green

| Run | Evidence | What it shows |
|---|---|---|
| Red | `evidence/setup-staff.red.log` | on main's sources: 40 of 46 tests fail. Nearly all because the set-up refuses the role `staff`; that `cashier` could take the drawer's money, not sell, and read the wages' balance was tried by hand in a practice shop of main first, with the set-up's own words |
| Green | `evidence/setup-staff.green.log` | 46 pass, 0 fail; the last three tests and two words of the reading came after it and are in the whole check |
| Breaks | `evidence/setup-staff-breaks.red.log` | 7 of 7 caught; the tests pass again after them. Four breaks of older scripts were of the role that is gone: taken out there, with a note |
| The whole check | `evidence/setup-staff-workspace.green.log` | `check: all passed`, on main: 1,842 tests pass, none fails, 5 are ignored; 2649 break anchors, each on one line |

## Not done

- **Who holds which role is listed nowhere,** so `role revoke` needs the grant's id from its own answer. Next.
- **`group:journal` at a place reaches every account that belongs to no place.** That is the design (`m3-access-structure.md`); no role
  we ship for a till has it any more.
- **`staff` can't ask what lies on the shelf:** `balance list` is a read of the journal, and `stock low` names only what runs short.
  "Have you a 38?" is asked at every till. On the open list, before version 1.

## Run it again

```
scripts/capped cargo test -p ledger-services --test setup_answers
scripts/capped cargo test -p ledgerd --test setup --test shop_from_nothing --test shipped_roles
verification/M8/setup-staff-mutations.sh     # exits 1 when every break is caught
```
