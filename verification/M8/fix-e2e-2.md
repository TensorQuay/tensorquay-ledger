# Verification report: M8, fix: the guided set-up, the shop's packs and a profile fit together

| | |
|---|---|
| Milestone | M8 |
| Task | Faults of the first end-to-end run: the set-up, the packs of a shop, and a company profile, each tested by itself, refused each other (design `docs/design/m7-shared-services.md`, tasks 7a and 7b) |
| Cases | The tests below; SET-006 and SET-012 changed |
| Date | 22 December 2026 |
| Base | `74abc9e` (main, one approval for every rule merged) |
| Verdict | **Done.** Each fault was shown first on the sources before the change. Every break was caught: 14 new, 2 older. The whole check passes. What is still open is under "Not done" |

## What was wrong

1. **A shop could not be set up by the guided way.** After `tql setup`, the packs that bring a shop's accounts were refused, as
   `CASH`, `SALES` and others were there already. With the packs first, the set-up stopped at its seventh step of thirteen, with
   six steps made.
2. **A company profile of a shop with locations could not be applied:** it wrote a location as an account of the kind `shop`,
   which no account has.
3. **The set-up did not say what the packs still ask.** Thirteen settings had to be found by reading the packs' files before
   the first invoice.
4. **A key longer than 200 characters** was refused as "the event is not well formed", which says neither what nor where. A
   set-up that knows the packs would have met it itself in a business with many of them.

## What was changed

- **One look before the first step** (migration 0075), for the set-up, a profile and a pack: which of the accounts, units,
  roles, locations, permissions and settings are there. What agrees is kept and said; what is the business's own stays; what
  can't be both stops it before anything is made.
- **An account that a pack kept is nobody's:** removing the pack leaves it, and an upgrade keeps it again.
- **A profile has locations** as locations (stock module's migration 0004). A file written before is read.
- **The set-up knows the packs that are there:** its places are locations, its answers settle the settings they can, and `next`
  names each other one with its label and command.
- **A key that is too long is invalid input,** with the limit and the length. The set-up's own key holds a digest of the packs.

## What a business may notice

- `pack install`, `profile apply` and `setup` answer `kept`: what was there already, and what differs.
- The permissions and settings a business has changed stay when a profile or the set-up is applied once more.
- A profile that can't be applied whole makes nothing. SET-006 said that the units before the fault are made; it was changed. SET-012 refused a role `cashier` of the business for persons; that one is kept now, and one for agents stops the set-up before its first step.
- The known issues lose two entries, and the recipe without the guided set-up.

## What it must do

| Promise | Tests (`crates/ledgerd/tests/shop_from_nothing.rs`, where no other file is named) |
|---|---|
| set-up, packs, set-up once more, a sale: the books as worked out by hand | `set_up_then_packs_then_a_sale` |
| packs, set-up, a sale | `packs_then_set_up_then_a_sale` |
| what can't be both stops it before the first step | `a_different_account_stops_it_before_the_first_step`; SET-006 (`profiles`) |
| a kept account is nobody's, and stays so at an upgrade | `a_kept_account_is_nobody_s`, `a_kept_account_is_kept_by_an_upgrade_too` |
| what the owner changed stays | `the_set_up_applied_again_keeps_what_the_owner_changed` |
| a second shop from the first one's profile, and from a file of before | `the_first_shop_s_profile_makes_a_second`, `a_file_of_before_is_read` |
| a stockroom is one | `a_stockroom_says_so` |
| the next steps name what the packs still ask | `the_next_steps_name_what_the_packs_still_ask` |
| keys fit, and one too long is said | `keys_have_a_length`, `a_key_too_long_is_said` |

## Run it again

```
scripts/capped cargo build -p tql -p ledgerd     # the tests run the tql that is built
scripts/capped cargo test -p ledgerd --test shop_from_nothing --test profiles
verification/M8/fix-e2e-2-mutations.sh           # exits 1 when every break is caught
scripts/check
```

## Red and green

| Run | Evidence | What it shows |
|---|---|---|
| Red | `evidence/fix-e2e-2.red.log` | on main's sources, without the two migrations: 13 tests fail |
| Green | `evidence/fix-e2e-2.green.log` | 316 tests: the shop from nothing, profiles, the set-up, packs, stock, sales, the first day, the modules and their migrations, the schema, and every test of the services and the rules |
| Breaks | `evidence/fix-e2e-2-mutations.red.log` | 14 of 14 caught; the tests pass again after them |
| Older breaks whose text moved | `evidence/fix-e2e-2-M7-T7b-setup.red.log` | 2, all caught |
| The whole check | `evidence/fix-e2e-2-workspace.green.log` | `check: all passed`, on main: 1,638 tests pass, none fails, 1 is ignored; 2,223 break anchors, each on one line |

## Not done

- **Whether an account may go below zero can't be changed afterwards** (`account.update`, a small task of its own): a kept
  account keeps what it had.
- **The stock of the first day** has no command with its cost yet; it is the next change, and still in the known issues.
