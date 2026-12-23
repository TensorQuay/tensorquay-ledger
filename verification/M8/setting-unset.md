# Verification report: M8: a setting's value can be taken back

| | |
|---|---|
| Milestone | M8 |
| Task | `setting.unset`: a line of the known issues, found with the way back from a backup |
| Cases | The tests below |
| Date | 23 December 2026 |
| Base | `0c5e2ca` (main, a break that doesn't build is not caught) |
| Verdict | **Done.** The fault was shown first on the sources before the change. Every break was caught: 15 new, 23 older. The whole check passes. What is still open is under "Not done" |

## What was wrong

A pack stayed for good once the business, or a profile, had set one of its settings. The removal was refused, "the business has set its own
value", and no command took a value back.

## What was changed

- **`tql setting unset --code C`** takes the value back from today, or from a later day with `--valid-from`; a setting that changes from a date
  requires the day. From then on the pack's default holds again. Never backwards.
- **The history stays:** a value taken back is one more row, without a value (migration 0079). What held on a day is read as before. A
  value set for a later day still comes, and the answer names that day.
- **Where the pack gives no default,** the answer says that what needs the setting is refused until it has a value.
- **"In use" means that a value of the business holds today or will.** A removal, a profile, the guided set-up and the check of a setting's shape
  all ask the same function. The removal's refusal names the command to give.
- **A setting that went with its pack** and has a history is kept as retired: it is not listed and takes no value. Another pack may bring
  its code again.

## What a business may notice

- A pack that stayed because of a setting can go now. A removed pack is not installed again, as before.
- A setting that was taken back is in no profile, and the guided set-up asks for it again where it has no default.

## What it must do

| Promise | Tests |
|---|---|
| the default holds from the day on, never backwards; what held and what is to come stay | `a_value_is_taken_back_from_a_day_on` (`pack_sections`) |
| without a default, the answer says so | `a_value_taken_back_without_a_default_says_so` (`pack_sections`) |
| a setting goes once no value holds or will; its history stays | `a_setting_goes_once_its_value_is_taken_back` (`pack_sections`) |
| a pack goes as its refusal says, and a profile has no such value | `a_pack_goes_once_its_settings_are_taken_back` (`shop_from_nothing`) |

## Run it again

```
scripts/capped cargo build -p tql -p ledgerd     # the tests run the tql that is built
scripts/capped cargo test -p ledgerd --test shop_from_nothing
scripts/capped cargo test -p ledger-gate --test pack_sections
verification/M8/setting-unset-mutations.sh       # exits 1 when every break is caught
scripts/check
```

## Red and green

| Run | Evidence | What it shows |
|---|---|---|
| Red | `evidence/setting-unset.red.log` | on main's sources, without the migration: 4 tests fail: `a_pack_goes_once_its_settings_are_taken_back`, `a_setting_goes_once_its_value_is_taken_back`, `a_value_is_taken_back_from_a_day_on`, `a_value_taken_back_without_a_default_says_so` |
| Green | `evidence/setting-unset.green.log` | 854 tests: the shop from nothing, sales, payouts, stock, packs, profiles, the service and migrations, and every test of the gate, the kernel and `ledger-control` |
| Breaks | `evidence/setting-unset-mutations.red.log` | 15 of 15 caught; the tests pass again after them |
| Older breaks | `evidence/setting-unset-older-1.red.log` to `-12.red.log` | the breaks of functions that this migration replaces, made in the new text: 23, all caught |
| The whole check | `evidence/setting-unset-workspace.green.log` | `check: all passed`, on main: 1,667 tests pass, none fails, 1 is ignored; 2,297 break anchors, each on one line |

## Not done

- **A payout's answer can name a day that no longer counts:** where the fee's tax code was set for a later day and taken back for that same
  day. Words only, no amount. It is put right with the next change of payouts.
- **A removal can be left stuck, as before this change and for every kind of object:** the installer tries each step first and then does them.
  When somebody sets a setting, or uses another object of the pack, between the two, that step is refused and the refusal is kept with
  the step's key: running the removal again gives it again. Seen in the code, not met.
- **No command takes back what is set for a later day without naming that day.** `setting.get --on` shows what holds on a day.
