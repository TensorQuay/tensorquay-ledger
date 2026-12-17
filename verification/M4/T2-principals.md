# Verification report: M4, task 2: the cache of principals

| | |
|---|---|
| Milestone | M4 Gate and `tql` |
| Task | T2 of `docs/design/m4-gate-tql.md` (the cache M3 designed and did not build) |
| Date | 30 November 2026 |
| Verdict | **Verified**: sign-ins and what an actor holds are served from the cache while the access epoch stays the same; every change to access is seen on the very next request; dates are checked against the database's clock every time |

## What was built

- **What an actor holds** (`ledger-control`): `Holdings::load` reads in one query the ids of the actor and its person
  and every permission of their grants that are not revoked, with the units each reaches and the grant's dates.
  `authorize_on` and `sight_on` are the M3 logic, unchanged, run on those rows at a moment of the database's clock
  (`clock`: the access epoch and the clock, one small query). The three grant queries of M3 (and the `live_grant!`
  of the last fix) are gone; a grant's dates are now checked in one place, `Granted::live`.
- **The cache** (`ledger-gate`, `principals.rs`), inside the service, at most 1,000 entries of each kind, the one
  used longest ago going first:
  - credentials by id: whom it signs in, its expiry, and a SHA-256 digest of its secret, never the secret. A request
    is served when the epoch, the digest and the expiry all agree; otherwise the database checks it as before, and a
    refusal is logged as before;
  - holdings by actor and person.
  Each is kept under the epoch read before it was loaded, so a change made in between is seen on the next request.
- `Gate::principal_cache()` reports how it has served.

What a request asks of the database, once the cache is warm: before, a sign-in transaction (setting the business and
checking the secret), the grant query of `authorize`, and the two queries of `sight`. Now, three small reads of the
epoch and the clock (one each for sign-in, `authorize` and the session); reading it once a request is left for when
M6 measures.

## What it must do

| Case | Test (`crates/ledger-gate/tests/principals.rs`) | Result |
|---|---|---|
| Served from the cache | `a_second_request_with_the_same_credential_is_served_from_the_cache` (one miss, then one hit) | Passed |
| Really served: the database is not asked (added after the first run of the breaks) | `a_sign_in_from_the_cache_does_not_ask_the_database_until_the_epoch_changes`: the credential changed behind the gate's back, without raising the epoch, still signs in from the cache; once the epoch rises it is asked again and refused | Passed |
| The secret is always checked | `a_wrong_secret_is_refused_even_for_a_credential_in_the_cache` (and logged as a failed sign-in) | Passed |
| A revoked credential, a disabled actor | `every_change_to_access_is_seen_on_the_very_next_request` | Passed |
| A moved unit, a revoked grant | `a_changed_grant_and_a_moved_unit_are_seen_on_the_very_next_request` | Passed |
| Time, without a change of the epoch | `time_windows_are_checked_on_every_request_without_a_change_of_the_epoch` (a credential that expires while cached) | Passed |
| Nothing of M3 changed | Every test of the gate, control and the service on the rewritten `authorize` and `sight`, before the cache: 151 passed; and the whole check after it | Passed |

## Run it again

```
. .dev/local.env && scripts/dev-db up
scripts/capped cargo test -p ledger-gate --test principals
timeout 3600 verification/M4/T2-principals-mutations.sh
scripts/check
```

## Red and green

| Evidence | What it shows |
|---|---|
| `evidence/T2-principals.red.log` | Before the code: the tests do not build (no `Gate::principal_cache`) |
| `evidence/T2-principals.green.log` | After it: all pass |
| `evidence/T2-check.green.log` | The whole check: 331 Rust tests, 44 guardrail tests, 39 tool tests, 323 break anchors found once each, the secret scan, the evidence audit |

## The tests were tested

| Evidence | What it shows |
|---|---|
| `evidence/T2-principals-mutation.red.log` | Ten breaks, ten caught (the second run): a cached secret not compared; a cached credential outliving the epoch; an expired credential served; cached holdings outliving the epoch; a grant that has ended still counting; the cache never serving; and the four breaks of M3 whose code moved here (the inputs a permission allows ignored; a grant before its start; a revoked grant; landing only at the grant's own unit) |

## What self-verification found

- **The first run of the breaks caught 9 of 10.** "The cache never serves" changed nothing: the count of hits rose
  inside the cache whether or not the gate then used what it found, and the first test counted hits. A test that
  needs the cache to really serve (the database would refuse, the cache does not ask) was added first; the second
  run caught every break.

- **The new check of break anchors (BLD-012) caught this task's own move at once**: six breaks of M3 and of the last
  fix pointed at the grant queries this task replaced. Each points at the same fault in the one load now, and the four
  of M3 are run again in this task's script.
- **A fault in my first load query**: a grant's dates were selected without being grouped, which PostgreSQL refuses
  (the grant's key is the business and the id together). Found by the first run of the actor tests.
- **A fault in my first test**: an async closure borrowing the gate would not compile. The red run was captured again
  so that it fails only for the missing cache.

## Not covered

- One read of the epoch per request, instead of three: an optimisation for when M6 measures.
- A cache shared between several services: phase 3, keyed on the same epoch.
