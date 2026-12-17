# Verification report: M2, task 1: parties

| | |
|---|---|
| Milestone | M2 Kernel |
| Task | T1 of `docs/design/m2-kernel.md` |
| Date | 28 November 2026 |
| Verdict | **Verified**, with the limits listed under "Not covered" |

## What was built

- **`migrations/0004_parties.sql`.** The tables `party` (identity: code and kind), `party_version` (name, phone,
  email, the time it takes effect, and which event superseded it), `party_role`, and `party_role_kind`, the roles a
  business's parties may have. Four roles ship with every business (customer, supplier, employee, own business),
  written by a trigger when a business is created; any other is a row (KER-031). `kernel.add_record` learns parties;
  `kernel.add_version` adds a version, keeping what the change does not give, and refuses a version that takes effect
  before the one it follows. One version is current, by a unique index. The event gains `inputs_digest`.
- **The gate** (`crates/ledger-gate`): `party.add`, `party.update` and the read `record.get` (a party as it stood at a
  time: the version in force then, or `"found": false`). A new input kind, a list of codes (`ledger-api`), for the roles;
  `tql` takes it as `--roles customer,supplier`.
- **No personal value in an event** (EVT-005). A party's name, phone and email live only in its versions. The event
  keeps the party's id and which personal fields were given. Because the stored inputs then differ from those sent, a
  repeated request is recognised by a SHA-256 digest of the inputs as sent, which the event keeps. The digest is a
  lookup aid and is not part of the hash chain.

## What it must do

| Case | Test (in `crates/ledger-gate/tests/parties.rs`) | Result |
|---|---|---|
| KER-010 | `ker_010_a_party_has_versions_and_the_one_in_force_is_read_as_of_a_time`: added 1 December, renamed 2 December; as of 1 December the old name, now the new; the phone not given is kept; two versions, one current | Passed |
| EVT-016 | `evt_016_as_of_a_time_before_it_existed_it_is_not_found` | Passed |
| EVT-005 | `evt_005_no_personal_value_is_kept_in_an_event`: no name, phone or email in any event's inputs or result; the stored inputs name the party by its id | Passed |
| A repeat | `a_repeat_of_a_command_with_personal_inputs_is_still_recognised` (and other inputs under the same key are a conflict) | Passed |
| KER-031 | `ker_031_a_party_role_is_data` (`patient` refused, then a row, then accepted; the four core roles shipped) | Passed |
| Codes and names | `a_party_code_is_used_once_and_an_unknown_party_is_named` (and an update that gives nothing is refused) | Passed |
| Order of versions | `a_version_cannot_take_effect_before_the_one_it_follows` | Passed |
| The service role | `the_service_role_cannot_write_the_party_tables` | Passed |

## Run it again

```
. .dev/local.env && scripts/dev-db up
scripts/capped cargo test -p ledger-gate --test parties
verification/M2/T1-parties-mutations.sh
scripts/check
```

## Red and green

| Evidence | What it shows |
|---|---|
| `evidence/T1-parties.red.log` (28 Nov, 13:35 UTC) | The seven tests before the code: all fail, there are no parties |
| `evidence/T1-parties.green.log` (28 Nov, 14:21 UTC) | Eight pass |
| `evidence/T1-check.green.log` | The whole check: 186 Rust tests, the crate graph (6 crates, 6 edges, all allowed), 43 guardrail tests, 32 tool tests, the secret scan, the evidence audit |

## The tests were tested

| Evidence | What it shows |
|---|---|
| `evidence/T1-parties-mutation.red.log` (28 Nov, 14:24 UTC) | Twelve breaks, twelve caught: a role the business does not have accepted; a party code not checked; one role shipped; an update that gives nothing accepted; a version before the one it follows; the version before not superseded; what an update does not give lost; the digest not kept; phone and email kept in the event; the event not naming the party; a repeat compared by the inputs kept; as of a time reading the current version |

## What self-verification found

- **A real fault, found by a test of M1.** The 24 callers of KER-011 began to fail with errors. The gate took a second
  connection from the pool, for the digest, inside a transaction that already held one; with 24 callers and 8
  connections, eight transactions waited for a ninth connection until the wait ran out. The digest is now computed once,
  before the transaction, and passed in.
- **A test of mine was wrong.** EVT-005 updated a party "now" (28 November), before its first version (1 December); the
  kernel rightly refused it. The test's update is now dated after.
- **Three gaps, found by the breaks** (first run 9 of 12): the test of an empty update was refused by the date check,
  not by the check it was for, and is now dated after the first version; no test gave a version dated before the one it
  follows, and one does now; EVT-005 found the party's id in the event's result, which always has it, and now looks in
  the stored inputs. Second run: 12 of 12.
- **M1's counts move on.** The tests that count migrations (now four), tables (now thirteen) and commands (now five)
  were updated with the change.

## Not covered

- Reading a party's personal values is not logged yet (the access log comes with access, in M3).
- `party.redact` and `party.merge`: task 8.
- Parties on entry lines (who owes): task 3.

## Screenshots

| Image | What it shows |
|---|---|
| `evidence/T1-parties.red.png`, `evidence/T1-parties.green.png` | The tests failing, then passing |
| `evidence/T1-parties-mutation.red.png` | The twelve breaks, each caught by name |
| `evidence/T1-check.green.png` | The whole check, all passed |
