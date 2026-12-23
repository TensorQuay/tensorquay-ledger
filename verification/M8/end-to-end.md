# Verification report: every milestone together, on a real install

| | |
|---|---|
| Milestones | M0 to M7, and what stands of M8 |
| Date | 23 December 2026 |
| Code | `1eeeae0` (public main), from a fresh clone |
| Verdict | **Every check of M0 to M7 holds. One of M8 doesn't:** a manager can't add a customer yet (known issues) |

## Why

Each milestone had closed on its own tests. On 22 December we first ran them all as one shop would meet them, on an install made
as the README says: 394 of 408 checks held, and the rest lay where two parts meet, or a part and a person. "Done" now means that
this run passes.

## What was run

One shoe shop, through `tql`, `ledgerd`, the scripts, https and a real browser, by an owner, a manager, staff and agents. The
right answers were worked out by hand beforehand; at the end every balance of stock, money and tax is compared with them.

| Part | Checks | Hold |
|---|---|---|
| Accounts, items, the first journals (M1) | 14 | 14 |
| People, holds, documents, history, erasing (M2) | 32 | 32 |
| Units, roles, reach, limits, personal data, and every command and read tried by those who may not (M3) | 77 | 77 |
| Previews that go stale, approvals, files of commands (M4) | 34 | 34 |
| Own fields, rules in words, calculations (M5) | 37 | 37 |
| The night's checks, tampering behind its back, the service killed in the middle of work, a backup on a new server (M6) | 27 | 27 |
| Packs, imports, reports, files, a profile, an agent's connection, https, the approval page, pages to print (M7) | 96 | 96 |
| What runs out, moves, fails and is closed (M3 to M6) | 20 | 20 |
| Stock, sales, GST, invoices, refunds, payouts, customers (M8) | 88 | 87 |
| A new shop: set-up, packs, the stock it owns, its first sale, a second shop from its profile, back from a backup | 34 | 34 |
| The books against the sums worked out by hand | 3 | 3 |
| **Together** | **462** | **461** |

- 158 of the 160 commands and reads were used with success. The other two are a pack's own (`document.move`) and a job's
  (`uncosted.flag`); their tests run in the whole check.
- **An upgrade from the oldest public version** (`b7b9d00`) kept its 28 events and their hashes unchanged, and that version's
  backup came back on today's in one command.

## Not done

- **The script of this run isn't in the repository yet,** so nobody else can run it again. It will be, before version 1.
- The busy shop of two years, the shop with two branches and the online shop with its files (M8, sections 3 and 9).
