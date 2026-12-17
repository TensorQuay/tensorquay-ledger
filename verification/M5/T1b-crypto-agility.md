# Verification report: M5, task 1b: every digest names its algorithm, and new digests are SHA-512

| | |
|---|---|
| Milestone | M5 Dictionary, rules, calculations |
| Task | T1b of `docs/design/m5-dictionary-rules-calculations.md` ("Task 1b in detail"); decision 0009 |
| Cases | EVT-019, EVT-020, EVT-021, ACC-025, GAT-027, GAT-028 |
| Date | 4 December 2026 |
| Verdict | **Verified**. The history written before the switch is untouched and labelled `sha256`, and everything written after it is SHA-512. The chain verifies across the switch, a relabelled row or a step back is caught, both kinds of credential sign in, and a request first sent before the switch is still recognised after it |

## What was built

- **`migrations/0023_hash_alg.sql`.** No earlier migration is edited.
  - **`kernel.event.hash_alg`:** `sha256` or `sha512`, the algorithm of the row's hash and its inputs digest. The rows
    already there get `sha256`, and then the default is dropped, so every new event must name its algorithm. The
    inputs digest's check follows the label: 64 hexadecimal digits for `sha256`, 128 for `sha512`.
  - **`control.pending_command.hash_alg`:** the same for a held command's inputs digest. The rows there get
    `sha256`, and the default for new rows becomes `sha512`.
  - **`foundation.credential.hash_alg`:**
    - the secret digest's length follows the label (32 or 64 bytes);
    - the default stays `sha256`, so a row written without a label is an old-style one, and its length check holds
      it to that.
  - **`kernel.append_event`:** SHA-512, with `|alg:sha512` hashed in, so a row's label cannot be changed afterwards.
  - **`kernel.verify_chain`:** hashes each row by its own label, refuses a `sha256` row after a `sha512` one ("goes back
    to an older algorithm"), and names an unknown label.
  - **`foundation.verify_credential`:** compares by the row's label. **`kernel.issue_credential`:** stores SHA-512.
- **The gate (`crates/ledger-gate`):**
  - **The inputs digest:** SHA-512.
  - **A repeated request:** compared by its stored event's own algorithm (`digest_by`).
  - **The preview token:**
    - its body names `"a": "sha512"`;
    - a token without it is refused as a stale preview (exit 6, rule `gate.token-algorithm`);
    - its digest is SHA-512.
  - **The sign-in cache key:** SHA-512.
  - **`state.hash`:** SHA-512.
  - **The feed:** names each event's `hash_alg`.
- **For the tests:**
  - `ledger_kernel::migrate_to(pool, version)` (sqlx's `run_to`);
  - `TestDb::at(version)`, a database as an older release left it.
- **`crates/ledger-kernel/build.rs`:** rebuilds the kernel when a migration changes (see "What self-verification
  found").

## What it must do

| Case | Test (`crates/ledger-gate/tests/crypto_agility.rs`) | Result |
|---|---|---|
| EVT-021: the switch changes no byte already written, and labels each row `sha256` | `evt_021_the_switch_changes_nothing_already_written` | Passed |
| EVT-019: three events of the release before, the upgrade, two after; verify passes; the latest hash is 128 digits; the labels and digest lengths are right per row | `evt_019_the_chain_verifies_across_the_switch` | Passed |
| EVT-020: a `sha512` row relabelled `sha256` breaks the chain at that row | `evt_020_a_relabelled_row_breaks_the_chain_there` | Passed |
| EVT-020: a row rewritten whole as SHA-256 after a SHA-512 row (label, hash and digest agree) is found as a step back | `evt_020_a_step_back_to_the_older_algorithm_is_a_fault` | Passed |
| ACC-025: a credential from before (SHA-256, 32 bytes) and one from after (SHA-512, 64 bytes) both sign in; a wrong secret is refused for each | `acc_025_credentials_from_before_and_after_the_switch_both_sign_in` | Passed |
| GAT-027: a request first sent before the switch gets its stored answer, marked replayed, with nothing written; other inputs under the key are a conflict | `gat_027_a_request_first_sent_before_the_switch_is_recognised_after_it` | Passed (it passed before the code as well: a guard that today's behaviour survives the switch) |
| GAT-028: a new token names `sha512`; the same token without it is a stale preview (exit 6) | `gat_028_a_token_without_its_algorithm_is_a_stale_preview` | Passed |
| **End to end:** the shop world's days 1 to 14 by the release before (`da7ec61`), the upgrade, days 15 to 28 by this release | `T1b-proof.sh` | **Passed.** The chain verifies over 164 events: 1 to 99 are `sha256` and 100 to 164 are `sha512`, and the latest hash has 128 digits. The balances equal the answer key's last day end (12 lines). The owner's day-1 credential (`sha256`, 32 bytes) and one issued after the upgrade (`sha512`, 64 bytes) both sign in |

The events "of the release before" in the tests are written as that release wrote them: by `kernel.append_event` at
version 22, with a SHA-256 inputs digest. The proof end to end uses the old release's own `ledgerd` and `tql`.

## Run it again

```
. .dev/local.env && scripts/dev-db up && scripts/capped cargo build
scripts/capped cargo test -p ledger-gate --test crypto_agility
timeout 3600 verification/M5/T1b-crypto-mutations.sh
git worktree add ../ledger-wt-old da7ec61 && cp -r .dev ../ledger-wt-old/
(cd ../ledger-wt-old && CARGO_TARGET_DIR=<old> scripts/capped cargo build -p ledgerd -p tql)
verification/M5/T1b-proof.sh <old>/debug
scripts/check
```

## Red and green

| Evidence | What it shows |
|---|---|
| `evidence/T1b-crypto.red.log` | Before the code: six tests fail for the reasons they name: no `hash_alg` column, no label, a latest hash of 64 digits, a token without `"a"`. GAT-027 passes (the guard). Captured by hand before `scripts/verify` was used for this task. Its exit code (101) is the one the run printed, added afterwards with a note saying so |
| `evidence/T1b-crypto.green.log` | After: 7 passed, run on a clean tree |
| `evidence/T1b-crypto-mutations.log` | The nine breaks: 9 caught by behavioural tests, 0 missed |
| `evidence/T1b-M2-T1-mutations-rerun.log` | M2 task 1's breaks run again with the moved line. The re-anchored break is caught by 3 tests. Seven others are missed; that is older than this task, see "Not covered" |
| `evidence/T1b-proof.green.log` | The proof end to end, passed. The folder of the old release's binaries, a path of the machine, is written `<old>/debug` in its command line, and the image was made again from the log |

## The tests were tested

Nine breaks, in `T1b-crypto-mutations.sh`. They use the harness as fixed in task 1: no `cargo test -q`, and only
behavioural tests are counted.
- the label not hashed with a new event;
- the verifier using one algorithm for every row;
- a step back to `sha256` allowed;
- a new event still labelled `sha256`;
- the old rows labelled as the new algorithm;
- the sign-in comparing every credential by SHA-512, or every one by SHA-256 (two breaks);
- a repeat compared by the new algorithm only;
- a token without its algorithm accepted.

## What self-verification found

- **The design's inventory of digests was wrong in three places**, found while writing the tests and corrected in the
  design with a date:
  - The stored inputs digest is made in SQL (64 digits); the token's digest is a different one (16 bytes, never
    stored).
  - `control.pending_command` also keeps an inputs digest.
  - `state.hash` is a digest too, never stored.
- **A new migration did not rebuild the program that carries the migrations.** `sqlx::migrate!` builds them in, and
  cargo did not know that. The first green run silently ran the 22 old migrations, and every test failed on a missing
  column. A break script of M2 had worked around this with `touch`. Now `crates/ledger-kernel/build.rs` tells cargo.
- **Five tests had the old world written in them, and needed changing:**
  - Two had the schema version as a number (22). They now compare with the newest migration built into the program.
    Two lists of versions are explicit by design, and gain 23.
  - The feed's hash length was 64; it is now 128 and labelled.
  - Two seeds wrote events without a label. They now name one, as every insert must.
  - Init's owner credential is now SHA-512.
  - The cache test's planted wrong digest is now SHA-512, because the length follows the label.
- **The proof script was wrong twice before it ran right.**
  - In `tql`, `--json` gives a command its inputs; the output format is `--output json`. With the wrong flag the
    credential file held the word `null`, and a non-empty check let it through. The check is now the credential's
    own form.
  - The balances have no `kind` field. Each was fixed and the proof run again.
- **One green run was made while M2's break script was rewriting `lib.rs`,** so it may have built a broken copy. It
  is not trusted; the green log is from a run on a clean tree.

## As built, against the design

- **The feed names each event's `hash_alg`.** It is not in the design: a reader of the feed needs to know which
  algorithm made each hash.
- **The event's label has no default,** so an insert that does not name it fails. The credential's label defaults to
  `sha256`, held by the length check; only an old-style write names none.
- **The event's hash length is not tied to its label by a constraint.** The verifier is the guard of the chain, and
  the owner of the schema can drop a constraint.

## Not covered

- **Decision 0009's later rules (later phases):**
  - TLS with a hybrid key exchange;
  - signatures with ML-DSA;
  - Argon2id for a password a person types (the ledger has none today).
- **`tql apply`'s file mark stays SHA-256 on purpose.** It is an identifier inside the idempotency keys of a file's
  lines. Switching it would make a file applied again run again.
- **Older than this task, found by the M2 re-run: seven of M2 task 1's breaks test nothing any more.** They change
  `migrations/0004_parties.sql` in functions that later migrations replaced:
  - `add_record` in 0005 and 0011;
  - `add_version` in 0005;
  - `append_event` in 0009 and after.
  
  BLD-012 checks that a break's text is there, not that it is the definition in force.
  - **Follow-up (not this task):** a guard that a break on an old migration names a function no later migration
    replaces, and M2's breaks re-pointed to the definitions in force.
- **Also older, found by task 1:** M1's break "a preview needs a key" (see `T1-test-services.md`).
