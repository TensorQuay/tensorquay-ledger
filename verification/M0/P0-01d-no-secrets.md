# Verification report: P0-01, addition: no secret and no private information in the repository

| | |
|---|---|
| Milestone | M0 Ground |
| Work package | P0-01, an addition asked for by the founder: the repository will be public |
| Date | 24 November 2026 |
| Verdict | **Verified** for secrets. One point was open before the repository could be made public (see "What the audit found"); it was closed the same day: `P0-01e-history-rewrite.md` |

## What was built

- `scripts/scan-secrets`, with four modes: what is staged, every tracked file, the whole history, and a check to run
  before the repository is first made public. It looks for private keys, cloud key ids, hosting tokens, chat tokens,
  provider keys, signed tokens, a password inside an address, and a password or key written out; and for files of a
  kind that holds secrets. It names the file and the line and never prints the secret.
- The commit hook now scans what is staged; the check scans every tracked file.
- `.gitignore` now keeps key and credential files out.
- Rule 13 of `docs/DEV-RULES.md`.

## What it must do

Case BLD-009 of `docs/design/test-cases/phase-0-foundation.md`.

| Test (in `scripts/tests/guard_test.sh`) | Result |
|---|---|
| BLD-009 a private key is refused | Passed |
| BLD-009 a cloud access key id is refused | Passed |
| BLD-009 a hosting token is refused | Passed |
| BLD-009 a password written out is refused | Passed |
| BLD-009 an api key written out is refused | Passed |
| BLD-009 a password inside an address is refused | Passed |
| BLD-009 an environment file is refused | Passed |
| BLD-009 a key file is refused | Passed |
| BLD-009 words about secrets, and a placeholder, are accepted | Passed |
| BLD-009 the tree is clean after the secret is removed | Passed |
| BLD-009 the history still holds it, and the history scan says so | Passed |

Every false secret in the tests is put together from pieces when the test runs, so the test file holds none.

## What the audit found

The whole history was read before the tool existed, and again with it: every version of every file and every commit
message, 22 commits.

| Looked for | Found |
|---|---|
| Private keys, key ids, tokens, passwords, a password inside an address, network addresses | None |
| Files of a kind that holds secrets | None |
| Authors and committers | One identity only, the company's |
| E-mail addresses in any file | Two, both invented for tests, in a domain that cannot exist |
| Private paths, names of machines, of people, of teams | None |
| Attribution lines | None |
| Names on this machine's own list of private names | **4 lines in 2 commits**: the first version of `.gitignore` listed a tool's own folder and file, and a later commit removed them. Nothing secret, but a name that is not to appear in public material |

So the tree is clean, and the history is clean of secrets. The history is **not yet clean of that one name**, and
`scripts/scan-secrets --publish-check` fails until it is. Removing it means rewriting the history, which changes the
id of every commit; the evidence logs name commits by id. That is the founder's decision, to be taken when the
repository is first made public.

## Run it again

```
scripts/tests/guard_test.sh
scripts/scan-secrets --tree
scripts/scan-secrets --history
scripts/scan-secrets --publish-check
```

## Red and green

| Evidence | What it shows |
|---|---|
| `evidence/P0-01d-no-secrets.red.log` | The eleven new tests before the code: ten fail, since nothing scans yet |
| `evidence/P0-01d-no-secrets.green.log` | All 37 guardrail tests pass |
| `evidence/P0-01d-history-scan.green.log` | The scan of the whole history: nothing found |
| `evidence/P0-01d-publish-check.red.log` | The check before publishing fails, as it should today: 4 lines of the history hold a listed name |
| `evidence/P0-01d-check.green.log` | The whole check, which now scans every tracked file |
| `evidence/P0-01d-no-secrets.red.png`, `evidence/P0-01d-no-secrets.green.png` | The failing and the passing test runs |

## What self-verification found

The first version of the scanner passed nothing it should have refused, and the tests said so:

1. **A result lost in a pipe.** The scanner set its "found" mark inside a pipe, where the shell forgets it. Six
   secrets were accepted. It now writes what it scans to a file and reads that.
2. **Noise on images.** Reading image files into a shell variable printed a warning for each. Binary files are now
   skipped by the search itself.
3. **The test file matched its own pattern.** One false secret was split in a way that still matched. It is now put
   together so that the file holds no match.

## Not covered

- A scan by pattern finds the secrets it knows the shape of. A secret of another shape, or a private fact written in
  plain words, is not found. The rule and the reader remain the first guard.
- The list of private names is on each machine, not in the repository; a machine without it cannot run the check
  before publishing, and the tool says so and fails.
- Nothing here protects a secret at run time. Real credentials are to come from the environment; that is designed
  with the service, in M1.

## Environment

Base commit `b5bd764` plus this change. Linux x86_64. Captured on 24 November 2026 between 02:23 and 02:25 UTC
(10:23 to 10:25 local time), as the head of each log records.
