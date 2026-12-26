#!/usr/bin/env bash
# The tests of M6's task 6, tested: each line below breaks, on purpose, a promise of the worlds over weeks or of a
# refusal kept under its key:
# - every day end compared, the first that differs named, a resumed run told apart;
# - steps that know their day;
# - a refusal kept, for the same request only, and not a refusal of permission.
# Then the replay's own tests, the keys' tests and the worlds through the real service are run. Every break must make at
# least one of them fail. The files are restored after each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the files it changes:
#   verification/M6/T6-day-ends-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
P=crates/ledger-sim/src/replay.rs
G=crates/ledger-gate/src/lib.rs
files="$P $G"
for f in $files; do
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
# not `cargo test -q`: it prints no "test <name> ... FAILED" line (found in M5, task 1)
run_tests() {
  if ! scripts/capped cargo build -q -p ledgerd -p tql -p ledger-sim >/dev/null 2>&1 || \
     ! scripts/capped cargo test -q -p ledger-sim --test replay --no-run >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p ledger-gate --test keys --no-run >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p ledgerd --test hard_stop --test worlds --no-run >/dev/null 2>&1; then echo "NOBUILD"; return; fi
  scripts/capped cargo test -p ledger-sim --test replay --no-fail-fast 2>&1 | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
  scripts/capped cargo test -p ledger-gate --test keys --no-fail-fast 2>&1 | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
  scripts/capped cargo test -p ledgerd --test worlds --test hard_stop --no-fail-fast 2>&1 | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
}

missed=0; caught=0
breaks() { # description, file, the text as it is (one line), the text broken
  local what="$1" src="$2" from="$3" to="$4" out failed
  if [ "$(grep -cF -- "$from" "$src")" != 1 ]; then echo "NOT RUN  $what (the text to break is not there exactly once)"; missed=$((missed+1)); return; fi
  FROM="$from" TO="$to" perl -0pi -e 's/\Q$ENV{FROM}\E/$ENV{TO}/' "$src"
  if git diff --quiet -- "$src"; then echo "NOT RUN  $what (the break changed nothing)"; missed=$((missed+1)); return; fi
  out="$(run_tests)"
  restore
  # a break that does not build proves nothing
  if grep -qE '^(NOBUILD|error: could not compile)' <<<"$out"; then echo "NOT RUN  $what (the broken code does not build)"; missed=$((missed+1)); return; fi
  failed="$(printf '%s\n' "$out" | grep -E '^FAIL ' | sed -E 's/^FAIL //' | sort -u)"
  if [ -n "$failed" ]; then
    caught=$((caught+1)); echo "CAUGHT   $what: $(printf '%s\n' "$failed" | wc -l) test(s) fail"; printf '%s\n' "$failed" | sed 's/^/           /'
  else
    missed=$((missed+1)); echo "MISSED   $what: no test fails"
  fi
}

breaks "a day end before the last is not compared" $P \
  '                if !differed && resumed == Some(false) {' '                if false {'
breaks "a run is never told apart as resumed" $P \
  '            resumed = Some(envelope["replayed"] == true);' '            resumed = Some(false);'
breaks "a step does not know its day" $P \
  '            day: Some(setup.zone.date_of(command.at)),' '            day: None,'
breaks "a refusal is not kept" $G \
  '                    if error.code == ErrorCode::Refused {' '                    if false {'
breaks "a refusal of permission is kept too" $G \
  '                    if error.code == ErrorCode::Refused {' '                    if error.code == ErrorCode::Refused || error.code == ErrorCode::Forbidden {'
breaks "a kept refusal answers another actor" $G \
  '            && kept["actor"] == principal.actor.as_str()' '            && true'

if run_tests | grep -qE '^(FAIL |NOBUILD|error: could not compile)'; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks: $caught caught, $missed missed or not run"
[ "$missed" -eq 0 ] && exit 1 || exit 2
