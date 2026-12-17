# Commit ids before and after the rewrite of 24 November 2026

On 24 November 2026 the founder had the local history rewritten before the repository was ever published, for two
reasons: the first version of `.gitignore` listed a name that is not to appear in public material, and every commit
is to carry the project's identity, `TensorQuay <dev@tensorquay.com>`.

The rewrite changed two things in every commit and nothing else: those lines of `.gitignore`, and the author and
committer. Messages, dates and every other file are as they were, and the files of the last commit are identical
before and after. But the id of every commit changed.

Evidence logs captured before the rewrite name commits by their old ids, in the line `# commit:` at their head, and
the reports written then name a "base commit" in the same way. Evidence is never edited, so those ids stay as they
were written. This table gives the id each of those commits has now.

| Id before | Id now | Commit |
|---|---|---|
| `34a2327` | `d8f4edb` | docs: add the product requirements and high-level architecture |
| `e98c5e1` | `6a434a3` | docs: add the verification plan and make end-to-end scenarios a release condition |
| `5b7e834` | `c88ca49` | docs: add the verification flow and test case design to the verification plan |
| `b6812ea` | `50e030a` | docs: align the three documents after a full review |
| `b1469e0` | `222f704` | docs: record the command name tql as decided |
| `49410eb` | `554c315` | docs(design): add exploration, detailed designs for phases 0 to 3 and the design review |
| `bfe66e2` | `05fc177` | docs: record the founder's decisions; add organisation structure, sign-in and a no-screens version 1 |
| `28f4fab` | `c710fe7` | docs(design): a command held for approval appends an approval.request event |
| `95120ed` | `872893c` | docs(design): correct the command count in the review |
| `aa791ed` | `1fd5119` | docs: state how the agent connects and the three guarantees on either path |
| `5ed88f4` | `192f81a` | docs: make the core trade-neutral; add layers, calculations and the People track |
| `49ae17a` | `edef8b9` | docs: refine the development plan and the test cases; add the development rules |
| `6d6ad97` | `9f659ca` | build: add the workspace, the check, the commit guardrails and the evidence tools (P0-01) |
| `e2012c7` | `82e6f79` | feat(sim): read case files strictly (P0-02, first task) |
| `fc668d8` | `1efb87c` | fix(build): an evidence log must agree with its name (P0-01 correction) |
| `5367ffb` | `0d303e2` | docs: design the layer dependencies and a hosted service with isolated tenants |
| `936893b` | `3ddffc8` | docs: set the goal and the scope: free agent-native ERP, CRM and HR, one business in one database |
| `c481a4a` | `bbad544` | docs(test): add the full test cases of the foundation |
| `b7a54ef` | `3b58c7c` | feat(sim): run a case against a command-line program and judge it (P0-02, second task) |
| `bde9711` | `913c3c5` | feat(sim): run a whole suite, report by requirement, and check the record is unchanged (P0-02, third task) |
| `5b29fd3` | `60c7054` | fix(build): keep private paths out of the head of an evidence log (P0-01 correction) |
| `b5bd764` | `ca3d71a` | feat(sim): a seeded random source and the answer-key ledger (P0-03, first task) |
| `63927a4` | `ce64f06` | build: keep secrets and private information out of the repository (P0-01 addition) |

The earlier history is kept in a backup outside this repository. It is not to be published.
