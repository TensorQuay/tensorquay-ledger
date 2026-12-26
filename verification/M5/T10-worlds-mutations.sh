#!/usr/bin/env bash
# The tests of M5's task 10, tested: each line below breaks, on purpose, the worlds as M5 extends them: the shop's
# answer key holding a journal over its limit (and only over it), the set-up writing the fields and the parties in force
# from the first of the year, the office's leave worked out by the answer key's own formula and pro rata and checked
# against the service's reply, and `tql apply` reading the registry again after a field line. Then the simulator's
# tests and both worlds through the real service are run. Every break must make at least one of them fail. The files
# are restored after each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the files it changes:
#   verification/M5/T10-worlds-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
W=crates/ledger-sim/src/world.rs
R=crates/ledger-sim/src/replay.rs
T=crates/tql/src/main.rs
files="$W $R $T"
for f in $files; do
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
# not `cargo test -q`: it prints no "test <name> ... FAILED" line (found in M5, task 1)
run_tests() {
  if ! scripts/capped cargo test -q -p ledgerd --test apply_file --test first_day --test office_world --no-run >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p ledger-sim --test m5_worlds --test replay --test world --no-run >/dev/null 2>&1; then echo "NOBUILD"; return; fi
  if ! scripts/capped cargo build -q -p ledger-sim -p tql >/dev/null 2>&1; then echo "NOBUILD"; return; fi
  scripts/capped cargo test -p ledger-sim --test m5_worlds --test replay --test world --no-fail-fast 2>&1 | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
  scripts/capped cargo test -p ledgerd --test office_world --test first_day --test apply_file --no-fail-fast 2>&1 | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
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

breaks "the answer key never holds a journal" $W \
  'amount > rule.limit_minor' 'amount > i64::MAX'
breaks "the answer key holds a journal at exactly its limit" $W \
  'amount > rule.limit_minor' 'amount >= rule.limit_minor'
breaks "the generator records a journal over the limit" $W \
  'if let Some(rule) = self.held(at, &movement) {' 'if let Some(rule) = None::<String> {'
breaks "the pro rata is not weighted by days" $W \
  '.map(|(days, value)| i128::from(*days) * i128::from(*value))' '.map(|(_, value)| i128::from(*value) * 365)'
breaks "the answer key works out another value than the service (the replay must see it)" $W \
  '.valued(&format!("{credited}.0")),' '.valued("15.0"),'
breaks "the set-up writes no fields" $R \
  'for field in &setup.fields {' 'for field in setup.fields.iter().filter(|_| false) {'
breaks "the parties are not in force from the first of the year" $R \
  '"--effective-at".to_string(),' '"--phone".to_string(),'
breaks "tql apply does not read the registry again after a field line" $T \
  'if words.first().map(String::as_str) == Some("field")' 'if false && words.first().map(String::as_str) == Some("field")'

if run_tests | grep -qE '^(FAIL |NOBUILD|error: could not compile)'; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks: $caught caught, $missed missed or not run"
[ "$missed" -eq 0 ] && exit 1 || exit 2
