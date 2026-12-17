# Verification report: M4, task 3: the state token

| | |
|---|---|
| Milestone | M4 Gate and `tql` |
| Task | T3 of `docs/design/m4-gate-tql.md` (cases GAT-011, GAT-015, GAT-016; GAT-002 again with a token) |
| Date | 30 November 2026 |
| Verdict | **Verified**: a preview answers with a token; a commit with a stale token, or a token of another command or other inputs, is a conflict and writes nothing; a commit without one is judged on the state as it is |

## What was built

- **What a command depends on** (`Handler::reads`, a `ReadSet`): `journal.post` names every balance its lines move
  (account, variant or currency, party); `party.update` and `item.update` their record; `document.move` its document.
  Other commands name nothing yet, so their token binds the command and its inputs only.
- **`kernel.lock_versions`** (migration 0018): the versions of a read set, read in the command's own transaction under
  the locks the kernel's writers take, in the kernel's own order (balances by account, variant, currency, party; then
  records; then documents). A balance or record that does not exist yet has version 0.
- **The token** (`crates/ledger-gate/src/token.rs`): `tqs1.` and the hex of a small JSON: the command, a digest of the
  inputs (SHA-256 of their JSON, keys in order), the versions. Not secret, not signed (decision 0007). Hex, not base64,
  so that nothing new is needed for a few hundred characters.
- **The pipeline**: after the limits, the versions are read; a commit that carries a token is checked before the
  handler runs (`gate.state-changed`, naming what changed and from which version to which; or `gate.token-mismatch`;
  a token that is not one is invalid input, exit 4); a preview answers with its token.
- **`tql --state-token <token>`** on any command; a read refuses it like `--key`.

## What it must do

| Case | Test | Result |
|---|---|---|
| GAT-002 with a token | `crates/ledger-gate/tests/token.rs`, `a_preview_gives_a_token_and_a_commit_with_it_on_the_same_state_is_done` | Passed |
| GAT-011 | `gat_011_a_stale_token_is_a_conflict_and_nothing_is_written` (the facts name LOC-BUGIS) | Passed |
| GAT-015 | `gat_015_a_commit_without_a_token_is_judged_on_the_state_as_it_is` | Passed |
| GAT-016 | `gat_016_the_token_covers_records_too` | Passed |
| A token is the preview's | `a_token_belongs_to_its_command_and_its_inputs` (other inputs; another command; not a token at all) | Passed |
| A token grants nothing | `a_token_from_another_actors_preview_is_judged_the_same` (staff may not post, token or not) | Passed |
| Under the kernel's locks | `the_versions_are_read_under_the_kernels_locks_until_the_command_ends` (another session cannot lock the balance or the record until the command ends) | Passed |
| GAT-011 end to end | `crates/ledgerd/tests/access_table.rs`, `gat_011_through_tql_a_preview_a_sale_by_another_and_the_stale_commit`: the owner's preview through `tql`, the manager's sale, the owner's stale commit (exit 6, nothing written), then the same without the token (exit 0) | Passed |
| Everything else | The whole workspace, with the three tests that list the migrations and the service role's functions moved to 18 and `kernel.lock_versions` | Passed |

## Run it again

```
. .dev/local.env && scripts/dev-db up && scripts/capped cargo build
scripts/capped cargo test -p ledger-gate --test token -p ledgerd --test access_table
timeout 3600 verification/M4/T3-token-mutations.sh
scripts/check
```

## Red and green

| Evidence | What it shows |
|---|---|
| `evidence/T3-token.red.log` | Before the code: five of the six gate tests fail, each because a preview has no token (GAT-015 passes: judging on the state as it is was already so) |
| `evidence/T3-token.green.log` | After it: the seven pass (with the test of the locks) |
| `evidence/T3-tql.red.log` | The test through `tql`, with `tql`'s change set aside: `--state-token is not an input of journal.post` |
| `evidence/T3-tql.green.log` | With it: passes |
| `evidence/T3-check.green.log` | The whole check: 339 Rust tests, 44 guardrail tests, 39 tool tests, 333 break anchors found once each, the secret scan, the evidence audit |

## The tests were tested

| Evidence | What it shows |
|---|---|
| `evidence/T3-token-mutation.red.log` | Ten breaks, ten caught on the first run: a commit's token not checked; a token binding the command but not its inputs; the versions not compared; a journal depending on no balance; a new version depending on no record; a balance's version read without its lock; a record's without its lock; a preview giving no token; and the two breaks of M1 whose lines moved (a dry run called a result; a read taking a key) |

## What self-verification found

- **`tql`'s option was written before its test.** To keep the order honest, the change was set aside, the test run
  and kept failing for that reason, and the change put back.
- **The check of break anchors found two breaks of M1 moved by this task** (the preview now carries its token; `tql`'s
  check of a read takes `--state-token`); each points at its fault in its new place, and both are run again here.
- **The first whole check failed on the linter**: a hand-written `% 2 != 0` where Rust has `is_multiple_of`. Fixed
  (no change of meaning), and the check run again; that capture was deleted with its manifest lines.
- **Faults in my tests**: a closure that could not return borrowed words; a manager granted no unit, whose sale was
  rightly refused for landing at the root; a balance's version expected as 1, where the receipt had made it 2.

## Not covered

- `hold.post`, `hold.void` and `event.reverse` name nothing yet: the kernel already refuses to resolve a hold twice or
  reverse an event twice; their tokens bind the command and inputs only.
- A balance or record that does not exist at the preview cannot be locked; its version is 0, and a commit after it
  appears is a conflict, as it should be.
