# Verification report: M8, fix: a cashier sees their own shop's documents

| | |
|---|---|
| Milestone | M8 |
| Task | A fix after the reach fixes: the role `cashier` that the guided set-up makes sees its own shop's documents only (design `docs/design/m3-access-structure.md`) |
| Cases | The tests below |
| Date | 22 December 2026 |
| Base | `90f4fe5` (main, the reach of the journal's commands merged) |
| Verdict | **Done.** The fault was shown on the sources before the change, by the guided set-up itself. Every break was caught, 7 of 7. The whole check passes |

## What it is

**The guided set-up's role `cashier` could read every shop's documents, entries and balances.** It was given journals and
their reading at its location, as the set-up says, and the reading of items and parties everywhere. A session sees as
far as the widest of its read permissions, whichever it is, so the wide one widened the narrow one. What a cashier
could write was held to their shop all along: that is asked of the permission itself.

Because the session saw everything, the two reach fixes did nothing for this role: a document of another shop was in
its sight.

## What was changed

- **The set-up** gives the cashier the reading of items and parties at the location too. Items, parties and settings
  have no unit, so all of them are read as before.
- **`permission.set` warns** when a role then sees more documents than its permissions on documents say, and names the
  two permissions. It is done all the same: the role is the business's own. A single command counts as its group does.
- **A role already made is not changed.** It belongs to the business. `docs/OPERATING.md` has the one command the owner
  runs, and the same advice for a role of one's own.
- **Every role we ship is looked at** by a test: the core's as the database ships them, the set-up's, and what each pack
  of the repository adds to them, alone and together. The next one of this kind is caught when it is written.
- **A command's handler may warn** in its reply, beside the rules' own warnings.
- **Employees:** `party.add` with the role `employee` warns that every role that serves customers can read a party's
  phone number and e-mail. `docs/OPERATING.md` says not to keep employees' personal data here yet.

## What it must do

| Promise | Tests |
|---|---|
| the set-up's cashier sees their own shop's documents, entries and balances, and every item | `the_cashier_it_makes_sees_their_own_shop_only` (`ledgerd`, `setup`) |
| no role we ship sees past its permissions on documents | `no_role_we_ship_sees_past_its_permissions_on_documents` (`ledgerd`, `shipped_roles`) |
| the answers of the set-up make the role so | `setup_answers` (`ledger-services`) |
| `permission.set` warns of it, and not where nothing is widened | `a_permission_that_widens_what_a_role_sees_is_set_with_a_warning` (`ledger-gate`, `roles`) |
| what counts as wide and narrow, a single command and an unknown one too | `a_wide_read_of_items_widens_a_narrow_read_of_documents` (`ledger-control`) |
| an employee is added with the warning, a customer without a word | `an_employee_is_added_with_a_warning` (`ledger-gate`, `roles`) |

## Run it again

```
scripts/capped cargo test -p ledgerd --test setup --test shipped_roles
verification/M8/fix-cashier-mutations.sh     # exits 1 when every break is caught
scripts/check
```

## Red and green

| Run | Evidence | What it shows |
|---|---|---|
| Red | `evidence/fix-cashier.red.log` | with main's sources: the set-up's cashier is given another shop's document (`found: false` was wanted); the role `cashier` is named by the look at every role; the set-up's answers, the warning of `permission.set` and the one of `party.add`: five tests fail, each for its own reason |
| Green | `evidence/fix-cashier.green.log` | 161 tests: `ledger-control`'s own, the roles and field classes, the set-up and its answers, the shipped roles, packs, access table, serve, MCP and profiles |
| Breaks | `evidence/fix-cashier-mutations.red.log` | 7 of 7 caught; the tests pass again after them |
| The whole check | `evidence/fix-cashier-workspace.green.log` | `check: all passed`, on main: 1,583 tests pass, none fails, 1 is ignored; 2,146 break anchors, each on one line |

## Not done

- **Two roles of one person can meet the same way:** the reading of journals at one shop by one role, and of items
  everywhere by the other. A session is the union of its grants. `role.grant` does not warn of it yet.
- **Sight for each kind of record**, so that a wide reading of items never widens documents, is a change of the design
  (`m3-access-structure.md`, "Later").
