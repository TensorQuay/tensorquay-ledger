#!/usr/bin/env bash
# The tests of M1's eighth task, tested: each line below breaks `ledgerd init` or the simulator's replay in one
# way, on purpose, and their tests and case W1-001 are run. Every break must make at least one
# test fail. The file is restored after each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the files it changes:
#   . .dev/local.env && scripts/dev-db up && verification/M1/T8-first-day-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
files="crates/ledgerd/src/init.rs crates/ledger-sim/src/replay.rs"
for f in $files; do
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
# W1-001 runs the built tql and ledger-sim, so they are built first, with the break in them
run_tests() {
  if ! scripts/capped cargo build -q -p tql -p ledger-sim >/dev/null 2>&1; then echo "NOBUILD"; return; fi
  scripts/capped cargo test -p ledger-sim --test replay --no-fail-fast 2>&1
  scripts/capped cargo test -p ledgerd --test init --test first_day --no-fail-fast 2>&1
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
F=crates/ledgerd/src/init.rs
breaks "init takes a time zone the database does not know" $F \
  'if !known {' 'if false && !known {'
breaks "init creates a second business" $F \
  'if let Some(there) = there {' 'if let Some(there) = there.filter(|_| false) {'
breaks "init creates no owner" $F \
  "\"insert into foundation.actor (business_id, code, kind) values (\$1::uuid, 'owner', 'person')\"" '"select $1::uuid"'
breaks "init takes a blank name" $F \
  'if value.is_empty() {' 'if false && value.is_empty() {'
F=crates/ledger-sim/src/replay.rs
breaks "a step the program finds invalid passes" $F \
  '(_, 4) => report.problems.push(format!("SIM-006: the program found {label} invalid: {message}")),' '(_, 4) => {}'
breaks "a refusal passes where the answer key records" $F \
  '(Outcome::Recorded, 0) => {}' '(Outcome::Recorded, 0 | 2) => {}'
breaks "a refusal passes whatever its rule" $F \
  '(Outcome::Refused { rule: expected }, 2) if *expected == rule => {}' '(Outcome::Refused { rule: _expected }, 2) => {}'
breaks "a balance that differs passes" $F \
  '(Some(want), Some(got)) if want == got => {}' '(Some(_want), Some(_got)) => {}'
breaks "a balance only in the record is not looked at" $F \
  'let mut names: Vec<&String> = expected.keys().chain(record.keys()).collect();' 'let mut names: Vec<&String> = expected.keys().collect();'
breaks "a zero in the record counts as a balance" $F \
  'if amount != 0 {' 'if true {'
breaks "a line under a party is written without it" $F \
  'if let Some(party) = line.party() {' 'if let Some(party) = line.party().filter(|_| false) {'
breaks "a movement of quantities and money is posted as quantities" $F \
  'n if n == movement.lines().len() => "quantity",' 'n if n > 0 => "quantity",'

if run_tests | grep -qE '^(test .* \.\.\. FAILED$|NOBUILD|error: could not compile)'; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks caught: $caught; missed: $missed"
[ "$missed" -eq 0 ] || exit 2
exit 1
