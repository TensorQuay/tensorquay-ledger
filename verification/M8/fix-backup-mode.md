# Verification report: M8, fix: a backup is its owner's only

| | |
|---|---|
| Milestone | M8 |
| Task | `scripts/backup` wrote the whole record for every user of the machine to read |
| Cases | The checks below |
| Date | 22 December 2026 |
| Base | `fe9200f` |
| Verdict | **Done.** The fault was shown first on the script as it was. 4 of 4 breaks were caught. The whole check passes. What is still open is under "Not done" |

## What was wrong

A backup was written with the mode the caller's umask gives. With the usual `022`, every user of the machine could read
it: every customer's name, phone number and e-mail, past every role and past the access log. That held from its first
byte, and for the part left while it was being written.

**What to do about backups made before this change:** `chmod 600` each of them, and look at who else can sign in to the
machine they are on.

## What was changed

- **`scripts/backup` works under `umask 077`** from its first line. An older part or `.sha256` of the same name is made
  anew, so that neither keeps a looser mode. An older backup of the same name is replaced, as before, by a file of the new
  mode.
- **`docs/KNOWN-ISSUES.md`,** new: what doesn't work yet on main, and what to do meanwhile. The README's status says that M5 to
  M7 are reopened, and why. Until now it said that everything in them works.
- **`docs/OPERATING.md`** says that a backup holds everything and is not encrypted, and what to do about it.

## What it must do

| Promise | Check (`scripts/tests/tools_test.sh`) |
|---|---|
| the backup, its SHA-256 and the part being written are readable by their owner only, whatever the caller's umask and whatever stood there before | `backup: the file, its SHA-256 and the part being written are their owner's only` |
| stopped half-way, it leaves no part behind | `backup: stopped half-way it leaves no part behind, and nobody else could read it` |

## The known issues, tried

Each issue, and each way round it, was tried once on the built program before it was written down:

| Issue | What was seen |
|---|---|
| the guided set-up and the shop's packs | set-up first: the two packs with the accounts are refused, `the code CASH is already used`; packs first: the set-up stops at step 7 of 13 |
| the way round | the commands on the page, read from the page and run in order, then goods received, a sale and an invoice: all accepted |
| goods without a cost | a sale: exit 1, `the record could not be read or written`; ten received at 26.00 beside ten without: an average of 13.00 |
| only the owner adds customers | a manager is refused; after the page's `permission set` line they add one, write a note and read it |
| a profile of a shop with locations | refused: `accounts [LOC-BUGIS]: kind: shop is not one of money, quantity, boundary` |
| no command for an install | a business backed up under `umask 022` (mode 600) and restored by `scripts/restore` into a new server: the same business is there |

The page said "set the settings the packs name" at first. That was not enough: the list shows which are empty, not which a
sale needs. The page now gives the commands.

## Run it again

```
scripts/tests/tools_test.sh
verification/M8/fix-backup-mode-mutations.sh     # exits 1 when every break is caught
scripts/check
```

## Red and green

| Run | Evidence | What it shows |
|---|---|---|
| Red | `evidence/fix-backup-mode.red.log` | on main's script: both checks fail, with mode 644 |
| Green | `evidence/fix-backup-mode.green.log` | every check of the scripts passes |
| Breaks | `evidence/fix-backup-mode-mutations.red.log` | 4 of 4 caught; the checks pass again after them |
| The whole check | `evidence/fix-backup-mode-workspace.green.log` | `check: all passed`, on main: 1,611 tests pass, none fails, 1 is ignored; 2,187 break anchors, each on one line |

## Not done

- **A backup is not encrypted.** Encryption inside `scripts/backup` is a task of its own.
- **Files that `tql` saves where a person asks** (a voucher, the accountant's file, a profile) have the mode the person's
  umask gives, as with any program.
