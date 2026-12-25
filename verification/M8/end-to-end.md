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

## Seven checks said more than they tested

Found on 24 December, when the run was rewritten for this repository. All seven were counted among the 461 that hold. The numbers
above stand as they were counted then; for these seven they show less than their words say.

| The check's words | What it tested on 23 December | What it tests now |
|---|---|---|
| money into the till this month equals the key | Nothing: the sum it should be compared with was never set | S$6,063.00, worked out by hand from the four amounts that went in |
| who is enrolled is listed | Nothing: any answer passed | In a practice shop nobody finishes enrolling: "nobody is enrolled by a link alone". On an install the owner enrols in the browser: "who is enrolled is listed: the owner" |
| the business customer's page shows what it bought | That the answer has the word "bought" | Two units and S$144.96 before tax: S$59.00 and S$99.00 less their GST. The invoice that was voided doesn't count |
| and a person is told by a task | That a task has the word "follow" | That the task's sentence names the rule and the unit that doesn't exist |
| the state has a hash | An answer without one passed | 128 hexadecimal digits |
| Mei, G2, since March 2025 | That the command ended well | That her record holds the grade and the day |
| a file of commands: two done, the oversell refused | That two or three were done and one refused | The four lines by themselves: done, done, refused, and the question at the end answered |

**Seven more, found the same day,** when the run was walked with on a new version:

- **Three could hold on an error nobody saw.** An answer of the database's that was an error was read like any other text, so "no name in
  it" was true. One of them looked for a change by hand that the database had refused: nothing had been changed. An error ends the step now,
  and a change by hand is one of three: named by its event's number, not noticed, or not taken by the database.
- **"Every balance equals its lines"** held also when the job said nothing of it; **"a shelf changed by hand"** and **"put right: nothing
  more to find"** asked only whether the job had run. They read what the job found.
- **"And that reading is on the log"** held by any older line. It counts before and after.

**One more, on 25 December:** "the job looks for low stock" held also when the job did nothing. The service runs the same jobs every 15 seconds; a
call in that moment says that it is busy, and ends well. One of the first six runs on an install met that moment, and the task it should have left was missing.
The run asks again now until the job has run.

**All fifteen hold as they are now,** on a practice shop and on a real install. One hid something: an event's reason, source, time or request changed
by hand went unnoticed until core migration 0082. That was found by reading, before the check was right. The others hid no fault of Ledger's.

## The same run, in this repository

`scripts/end-to-end` and `verification/end-to-end/`, since 25 December 2026. Whoever contributes can run it ([how](../../CONTRIBUTING.md#before-you-open-a-pull-request)).

| | Checks | Hold |
|---|---|---|
| A practice shop (`--draft`) | 526 | 526 |
| A real install, with https, the approval page in a browser and a backup restored | 560 | 560 |
| A shop that began on `b7b9d00`, brought up to this version, and its old backup on this version | 57 | 57 |

- **From a fresh clone,** 25 December 2026, `744c088` cloned from GitHub, every program built in the clone, on six cores: the upgrade 57 of 57, the install
  554 of 554 (all there were in that version), exit 0, 6 minutes 21 seconds after the clone. Left standing was one folder of Chrome's in `/tmp`, 8 KB;
  since then Chrome's temporary files go with the run's own folder.
- **On today's packs.** Until `744c088` the main shop of the run stopped at version 1.1 of its packs, and only the shops made beside it had the newest. It
  is brought up to the newest there is now, whichever that is, and everything after that runs on it: six checks more, and no fault found.
- **No check was lost in the rewriting.** The 499 of 24 December are there, by their words and in the same order, but for these:
  "the job looks for low stock, round 1" to "round 6" are one check now, as their number depended on how much had happened before,
  "who is enrolled is listed" has the words above, and the five on events and entries changed by hand are eleven.
- **The run knows how many checks it has.** One that ends early has fewer, and says so. Before, all the checks it still had would
  have held, and it would have looked whole.
- **It takes down what it made,** by a list written before each thing is made, also when it is stopped half-way.
- On the main of 22 December (`5c5e851`) it finds that day's four serious faults again, each by its own check: the set-up and the packs refuse each
  other ("pack after the set-up"), a rule sets itself off ("the follow-up ran once"), a backup can't come back on a new machine ("the shop comes
  back from it in one command"), and the approval page shows cents ("the page says the money as a person does"). 63 of the 503 checks it gets to
  fail there; 22 of those only because the command or the pack didn't exist yet, so they are no faults found.
- **For the fourth there was no check.** The run approved S$1,234.00 on the page and never asked how the page writes it. Red on the old version
  showed that; the check is new.
- **On a phone:** the approval page is looked at on a screen 360 px wide, with a sale of two lines and an item with a pack's fields. Nothing
  stands beyond its edge. On the main of 22 December the page was 420 px wide there.
- **How long:** about four minutes for an install, five with the upgrade, on six cores and with the programs of this version built.
- `scripts/release-gate` asks for it, the upgrade from `b7b9d00` with it. `--no-install` leaves it out, and the gate's last line says so.
- **162 of the 163 commands and reads are used with success.** The one that isn't is `document.move`: no pack that comes with Ledger lists a move a
  person may make, each belongs to its document's own command. The run asks that it is refused. `uncosted.flag` is the job's own command: the run
  starts the jobs in a shop that sold goods without a cost, and reads the two tasks.
- `scripts/check` doesn't run it: that would need an install.

| Run | Evidence | What it shows |
|---|---|---|
| Red | `evidence/end-to-end.red.log` | today's run on an install of the main of 22 December: the four faults by name |
| Green | `evidence/end-to-end.green.log` | the upgrade from `b7b9d00` and a fresh install: all hold |
| Green, on today's packs | `evidence/end-to-end-packs.green.log` | the same with the packs brought up to today's |
| Breaks | `evidence/end-to-end-breaks.red.log` | 6 of 6 noticed: a refund the counter's agent may give by itself, a cent more in one balance, a step left out, a step in no list, a thing left standing, an install's name taken |
| The whole check | `evidence/end-to-end-workspace.green.log` | `check: all passed`, on main: 1,806 tests pass, none fails, 5 are ignored; 2,588 break anchors, each on one line |

## Not done

- The busy shop of two years, the shop with two branches and the online shop with its files (M8, sections 3 and 9).
