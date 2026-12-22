# Milestone summary: M7, Shared services

| | |
|---|---|
| Milestone | M7 Shared services (`docs/design/DEV-PLAN.md`; `docs/design/m7-shared-services.md`; decisions 0012, 0013, 0014) |
| Built | The design merged 6 December 2026 (#83); built 6 to 14 December; the runs on hosted models 22 December. Pull requests up to #135 are the private repository's, from before the public preview |
| Result of the exit test | **Passed**, with one gap found by its last part and handed to M8: no agent role may record a sale with M8's own command, and the skill doesn't name it (`T9e-runs.md`) |
| Checkpoint for the founder | `HAND-CHECK.md`: five things to try by hand, rehearsed as written on a real install with a real browser (`evidence/HAND-CHECK-rehearsal.green.log`, 14 December). The hand checks are deferred until version 1 works, by the founder's decision |

## What the milestone had to show

| Task | Cases | State | Report | Pull request |
|---|---|---|---|---|
| T0 Design | The design, packs first | Merged before any test | `docs/design/m7-shared-services.md` | #83 |
| T1a A rule belongs to its layer | | Verified | `T1a-rule-layers.md` | #84 |
| T1 A pack's manifest and plan | | Verified | `T1-pack-plan.md` | #85 |
| T2 The installer | | Verified | `T2-installer.md` | #86 |
| T3 An install that stops part-way | | Verified | `T3-install-failures.md` | #87 |
| T4 A pack removed | | Verified | `T4-remove.md` | #88 |
| T4b A pack upgraded | | Verified | `T4b-upgrade.md` | #89 |
| T5 A question answered | RPT-001, 003, 004, 005, 009, 010, 011, 013 | Verified | `T5-reporting.md` | #90 |
| T5b The business's own measures | RPT-007, 008, 014 | Verified | `T5b-measures.md` | #91 |
| T5c Fields as groupings | RPT-002 (the year) | Verified | `T5c-fields.md` | #92 |
| T5d A posting says when it takes effect | KER-033, KER-034, RPT-002 by month | Verified | `T5d-dated-postings.md` | #94 |
| T5e A measure over a field; a pack's measures | RPT-006 | Verified | `T5e-field-measures.md` | #95 |
| T5f Saved reports | RPT-012 | Verified | `T5f-saved-reports.md` | #96 |
| T5g A business measure over money, in its currency | RPT-015 (found in T8d) | Passed | `T5g-money.md` | #130 (design), #131 |
| T6a-e Import: upload, mapping, preview, apply, guards | IMP | Passed | `T6a`-`T6e` | #97, #99-#102 |
| T7a The company profile | | Passed | `T7a-profile.md` | #103 |
| T7b The guided set-up and opening balances | SET-007 to SET-023 | Passed | `T7b-answers.md`, `T7b-setup.md` | #115, #116 |
| T7c One command installs Ledger | | Passed | `T7c-install.md` | #104 |
| T8a-e Exports: entries, records, voucher, report page, files | EXD, ACC-026, AGT-011 | Passed | `T8a`-`T8e` | #117-#126 |
| T9a-d The agent: tql over https, the skill, MCP, the evaluation | AGT-001 to 010 | Passed | `T9a`-`T9d` | #105-#107, #109 |
| T9e The scored runs | P1-11's done-when | Part 1 (the runner) passed; part 2 (the runs) done | `T9e-runner.md`, `T9e-runs.md` | #114, this pull request |
| T9f What the first runs taught | SET-024, AGT-012, AGT-013 | Passed | `T9f-describe.md`, `T9f-skill.md` | #127-#129 |
| T10a https by a proxy | WAY | Passed | `T10a-tls.md` | #110 |
| T10b The approval page | APR-001 to 015 | Passed | `T10b-signin.md`, `T10b-page.md`, `T10b-link.md` | #111-#113 |
| T11a The operator's commands on an install | OPC-001 to 005 | Verified | `T11a-operator.md` | #132 (design), #133 |
| Fixes | BLD-016; test services at night; the approval page in a real browser (APR-016, found by the hand check) | Verified | `fix-anchors-follow-views.md`, `fix-night-services.md`, `fix-page-origin.md` | #93, #98, #134 |
| T11 Exit | The hand check, rehearsed; this summary | Verified | `HAND-CHECK.md`; this file | #135, this pull request |

## The exit test
M7's exit test (`m7-shared-services.md`, section 1), one line each, with where it is shown:

| The exit test says | Shown by | State |
|---|---|---|
| A reference pack installs, upgrades and removes cleanly | PCK cases (T2 `T2-installer.md`, T3 `T3-install-failures.md`), the upgrade (T4b `T4b-upgrade.md`), removal (T4 `T4-remove.md`); hand check 3 | Passed |
| A trade pack cannot loosen a country pack's rule | PCK-007 (T2): `ref-trade-loose` refused at the preview, naming the rule and its layer, nothing written; the layers (T1a `T1a-rule-layers.md`); hand check 3 | Passed |
| The office's reports equal its answer key | RPT-002 on the office's year through `tql`, at the year's end (T5c `T5c-fields.md`) and month by month (closed by T5d `T5d-dated-postings.md`); RPT-001 the shop's 28 day ends (T5 `T5-reporting.md`) | Passed |
| A messy spreadsheet imports with a proposed mapping and a dry run, flags its duplicates, and imports twice with the same result | IMP-001 to 014: the reader and the file's own text (IMP-001, 011, 012: T6a), the mapping (IMP-002 to 004: T6b), the preview and its duplicates (IMP-005: T6c), apply, twice and after a fix (IMP-006 to 010, 014: T6d), the guards (IMP-013: T6e); hand check 2 | Passed |
| A fresh business is set up from a pack | SET-001 to 014: the company profile (SET-001 to 006: T7a), the set-up's answers (SET-007 to 012: T7b `T7b-answers.md`), the set-up through `tql` and the first sale (SET-012 to 014: T7b `T7b-setup.md`); the install (T7c); hand check 1 | Passed |
| The agent, through its tools, answers the reporting questions of the evaluation set and meets a refusal as the design says | The harness and its scorer with a stand-in model, AGT-001 to 013 (T9d, T9e part 1, T9f, T8e); the paths by hand (hand check 5). On two hosted models, tools by `tql` and by MCP, three tries each: AGT-005, 006 and 007 (`T9e-runs.md`) | Passed |
| Every earlier case still passes | `scripts/check` at the hand check's merge (14 December) and at every merge since, M8's included; every break script that plants on a changed file run again at each task | Passed |

## What M7 found and fixed
Building M7 found faults and gaps, several of them left by milestones already closed, each fixed with a test that
failed first. The ones that mattered most:

| Found by | What | Fixed in |
|---|---|---|
| T1a | A gap in M5, closed and verified: a pack's rule could be overwritten by the business's own command on its code, so a trade pack could loosen a country rule | Rule layers by code ownership (T1a); RUL-004 now tries the business's own commands |
| T3 | Two requests of one key at once could end in an error, a gap since M1 narrowed in M6; a rate row with another name for a key was stored with the key empty (M5); `scripts/check` did not run one of M6's tests | One done and its replay, 40 pairs; the row refused; the test in the check |
| T4 | A removed pack installed again answered "installed" and did nothing | Refused by the installer and in the database |
| T5e | Removing a pack ignored values held on journal lines, and measures that read the pack's | Both counted; the removal says which |
| T6e | Two applies of one import at once: the slower was refused | Both answer `applied`; each row recorded once |
| T7c | The first design gave containers their passwords as settings, readable by anyone who may inspect them | Each container gets only its one file, read-only |
| T8a | Narrowed to an account, every accountant's file was refused | Whole entries kept, so the file balances |
| T8c | A voucher printed the database's day, not the business's; Chinese would have printed in Japanese forms | The business's clock; the Simplified Chinese face taken |
| T8d | A business measure over money was worked out in minor units (S$56.25 read 5625.00), and earlier tests pinned it | T5g: money in its currency's units |
| T9a | `tql` could not speak https, and would have sent a credential in clear to any `http://` address | TLS 1.3 client; plain http refused except to this machine |
| T9d | The feed did not say whom an agent acted for | `event list` gives `for` |
| T9e's first runs | The agent could not see empty accounts or an unknown SKU, so it guessed | T9f: `business describe`, the skill's rules |
| T10b | A sign-in session opened every request's approval page, not only its own | The SQL parameters named apart; a test of a second request |
| T11a | An installed business had no documented way to run a pack, a job or a lost owner's reset; and the reset (M3) left the lost credential working | `scripts/ledgerd --name`; the reset revokes the owner's other credentials |
| The hand check's rehearsal (T11) | The approval page refused every real browser's forms: it answered `Referrer-Policy: no-referrer`, so a browser sent its own forms as `Origin: null`. Its tests built their requests by hand | `same-origin`; APR-016 sends what a browser sends; the rehearsal drives a real browser |
| T5g's re-runs | Since T8e a break of T5 (the report's own time-limit answer) went uncaught | RPT-011 asks for the report's own words |

Lessons kept for M8: re-run the earlier scripts of any function changed or leaned on, chosen by behaviour as well as
by file; never cut a search for affected tests short; a break script's first run must also pass on the code as it is;
a page is tested in a real browser too, since hand-built requests send only what the test chose.

## What M7 took

- **Planned:** 44 working days of one experienced developer; re-estimated at M6's close as about 10 calendar days.
- **Took:** 9 calendar days to build, 6 to 14 December. The runs on hosted models came on 22 December, when their key did.
- **It grew:** https in `tql`, the skill, MCP, the evaluation with its runner, the approval page with its sign-in, the https proxy
  (decision 0014), and the describe tools the first runs showed the agent needed.
- **The plan from here** is M8's: `docs/design/m8-shop-track.md`, section 12. M8 started on 16 December, before this summary, because nothing in it
  waited for the runs.

## Waiting for the founder
- **A business of one person, and a rule that asks for approval** (found by the hand check). A request that a rule
  holds is decided by another person: not the one who asked, nor the person an agent asked for (decision 0007). In a
  business whose only person is the owner, such a request can never be decided: the owner's own agent's journal over
  S$5,000 was held with `approvers: []`. The choices:
  - **Keep it:** a rule that asks for approval needs two people; the install of such a pack warns a business of one.
  - **Recommended: a rule may also ask for confirmation.** The person an agent acts for confirms what the agent
    asked, on the same page; a person's own command is not held by it. Approval by another person stays as it is.
    That is the human check on an agent that a one-person shop needs. About two days, in M8.
- **The hand checks of M3 to M7,** deferred by the founder on 5 December until version 1 works end to end. Each
  `HAND-CHECK.md` stays rehearsed as written.
- **Nothing else.** The repository is public as an early preview since 17 December; the first release is version 1.
