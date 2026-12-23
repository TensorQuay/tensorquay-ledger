#!/usr/bin/env bash
# The tests of M3's eighth task, tested: each line below breaks the shop's setup or a cell of the can-and-cannot table in one way, on purpose, and
# only the end-to-end tests are run: the simulator's setup, the whole month, and the table through tql. Every break must make at least one test fail, and keep the code valid, so
# that it fails the test it is for (M2, task 2). The file is restored after each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the files it changes:
#   . .dev/local.env && scripts/dev-db up && verification/M3/T8-world-table-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
# M4, task 1 (30 November 2026) moved the commands into crates/ledger-gate/src/handlers/: the anchors that moved
# with them point there now, on the same faults.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
files="crates/ledger-sim/src/replay.rs crates/ledger-gate/src/lib.rs migrations/0017_field_classes.sql crates/ledger-gate/src/handlers/reads.rs migrations/0021_expiry_propose.sql"
for f in $files; do
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
# The migrations are built into the kernel crate: touch it so that a broken migration is really the one tested.
run_tests() {
  touch crates/ledger-kernel/src/lib.rs
  if ! scripts/capped cargo build -q -p tql -p ledger-sim >/dev/null 2>&1; then echo "NOBUILD"; return; fi
  scripts/capped cargo test -p ledger-sim --test replay -p ledgerd --test access_table --test first_day --no-fail-fast 2>&1
}


missed=0; caught=0
breaks() { # description, file, the text as it is, the text broken
  local what="$1" src="$2" from="$3" to="$4" out failed
  if [ "$(grep -cF -- "$from" "$src")" != 1 ]; then echo "NOT RUN  $what (the text to break is not there exactly once)"; missed=$((missed+1)); return; fi
  FROM="$from" TO="$to" perl -0pi -e 's/\Q$ENV{FROM}\E/$ENV{TO}/' "$src"
  out="$(run_tests)"
  restore
  # a break that does not build proves nothing
  if grep -qE '^(NOBUILD|error: could not compile)' <<<"$out"; then echo "NOT RUN  $what (the broken code does not build)"; missed=$((missed+1)); return; fi
  failed="$(printf '%s\n' "$out" | grep -E '^test .* \.\.\. FAILED$' | sed -E 's/^test (.*) \.\.\. FAILED$/\1/' | sort -u)"
  if [ -n "$failed" ]; then
    caught=$((caught+1)); echo "CAUGHT   $what: $(printf '%s\n' "$failed" | wc -l) test(s) fail"; printf '%s\n' "$failed" | sed 's/^/           /'
  else
    missed=$((missed+1)); echo "MISSED   $what: no test fails"
  fi
}

# A break must be written on one line: the check that it is there exactly once reads each line as its own pattern.

S=crates/ledger-sim/src/replay.rs
G=crates/ledger-gate/src/lib.rs
R=crates/ledger-gate/src/handlers/reads.rs
M=migrations/0017_field_classes.sql
# M5 task 1c: a break that names $Lnnnn is re-pointed to the definition in force (a later migration replaced the first)
L0021=migrations/0021_expiry_propose.sql
breaks "the setup gives no unit" $S \
  '    for unit in setup.units.iter().filter(|unit| unit.parent.is_some()) {' '    for unit in setup.units.iter().filter(|_| false) {'
breaks "a location is given no unit" $S \
  '        if let Some(unit) = &account.unit {' '        if let Some(unit) = account.unit.as_ref().filter(|_| false) {'
breaks "the audit trail is anyone's" $R \
  'const AUDIT: &str = "audit";' 'const AUDIT: &str = "self";'
breaks "staff post journals" $L0021 \
  "    (b, 'staff', 'group:master-data-read', 'unit', null)," "    (b, 'staff', 'group:journal', 'unit', null),"
breaks "the accountant reads no audit trail" $L0021 \
  "    (b, 'accountant', 'group:audit', 'all', null)," "    (b, 'accountant', 'group:journal', 'all', null),"
breaks "the accountant sees personal fields" $L0021 \
  "    (b, 'accountant', 'class:cost', 'all', null)," "    (b, 'accountant', 'class:personal', 'all', null),"

if run_tests | grep -qE '^(test .* \.\.\. FAILED$|NOBUILD|error: could not compile)'; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks caught: $caught; missed: $missed"
[ "$missed" -eq 0 ] || exit 2
exit 1
