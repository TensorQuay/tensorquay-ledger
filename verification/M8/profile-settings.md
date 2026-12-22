# Verification report: M8: a profile carries the settings, and nothing that can't be made elsewhere

| | |
|---|---|
| Milestone | M8 |
| Task | The settings of a company profile, and what a removed pack leaves behind |
| Cases | The tests below |
| Date | 23 December 2026 |
| Base | `5e06372` (main, the stock of the first day) |
| Verdict | **Done.** Each fault was shown first on the sources before the change. Every break was caught: 9 new, 11 older. The whole check passes. What is still open is under "Not done" |

## What was wrong

1. **A second shop made from the first one's profile could sell nothing.** The file had the accounts, the locations and the rest, and
   none of the settings that say which account a sale goes to. Nothing said that they were missing.
2. **A profile could stop part-way in the next business, and what was made before stayed.** A pack's removal retired its fields and
   left its calculation, which named one of them. The profile carried the calculation to a business where it could not be made.

## What was changed

- **The settings go along, but for what may be each business's own** (migration 0077). An account, a location, a choice, a yes or no,
  an amount and a day go; a text never does by itself (a registration number, a name), nor what changes from a date (whether the
  business is registered for a tax). A shape that comes later stays out until somebody decides. A pack may say otherwise of a
  setting (`in_profile`), but not of one that changes from a date.
- **What is left out is named, never its value,** in the file, in the export's answer and when the file is applied: "Tax registration
  number: give this business's own, ..." with the command. What the new business has given already is not asked for.
- **The values are set last,** after everything they may name.
- **A pack's calculation goes with the pack** (`calculation.retire`, the installer's).
- **A removal is refused while something of the business's own names one of the pack's fields:** a calculation, a rule, a measure or a
  saved report, each named.
- **A profile leaves out what names a retired field,** and says which and why: for a business that removed a pack before this.

## What a business may notice

- **A file of this version is refused by an older Ledger:** it knows neither the header's `left_out` nor the section of the settings.
- A pack that could be removed is not any more, while something of the business's own names one of its fields.
- **The file names accounts and locations by their codes and names.** An account named after a person carries that name into the next
  business. The operator notes say to look at the file before giving it to somebody else.

## What it must do

| Promise | Tests |
|---|---|
| a second shop made from a profile has the settings, sells with its tax once it has given its own, and is asked for those by name; the file holds the value of none | `a_second_shop_made_from_a_profile_sells` (`shop_from_nothing`) |
| every shape of a setting is decided on; a text stays out, a pack's word goes both ways | `only_settings_that_say_nothing_of_a_business_go_along` (`shop_from_nothing`) |
| a removal takes the pack's calculation, and is refused while the business's own names a field of the pack | `a_removal_leaves_nothing_that_names_what_is_gone`, `pck_020_what_has_no_retiring_command_is_kept_and_said_so` (`packs`) |
| a profile leaves out what names a retired field, says so, and goes to another business whole | `a_profile_leaves_out_what_names_a_retired_field` (`packs`) |

## Run it again

```
scripts/capped cargo build -p tql -p ledgerd     # the tests run the tql that is built
scripts/capped cargo test -p ledgerd --test shop_from_nothing --test packs --test profiles
verification/M8/profile-settings-mutations.sh    # exits 1 when every break is caught
scripts/check
```

## Red and green

| Run | Evidence | What it shows |
|---|---|---|
| Red | `evidence/profile-settings.red.log` | on main's sources, without the migration: 5 tests fail: `a_profile_leaves_out_what_names_a_retired_field`, `a_removal_leaves_nothing_that_names_what_is_gone`, `a_second_shop_made_from_a_profile_sells`, `only_settings_that_say_nothing_of_a_business_go_along`, `pck_020_what_has_no_retiring_command_is_kept_and_said_so` |
| Green | `evidence/profile-settings.green.log` | 711 tests: the shop from nothing, packs, profiles, the set-up, the migrations and modules, and every test of the gate, the kernel and the services |
| Breaks | `evidence/profile-settings-mutations.red.log` | 9 of 9 caught; the tests pass again after them |
| Older breaks on `control.pack_object_use`, which 0077 replaces | `evidence/profile-settings-older.red.log` | 11, in seven scripts, run alone by `ONLY`, all caught |
| The whole check | `evidence/profile-settings-workspace.green.log` | `check: all passed`, on main: 1,652 tests pass, none fails, 1 is ignored; 2,254 break anchors, each on one line |

## Not done

- **A step that needs another step of the file can still stop a profile part-way.** Each step that needs none is tried before the first
  is made; the others can't be. The answer names the step, and what was made stays. The operator notes say so.
- **A business can't take back its own calculation:** there is no command for it. One that names a pack's field keeps that pack.
- The known issues lose the line on a profile after a removed pack.
