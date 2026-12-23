#!/usr/bin/env bash
# The tests of P0-03, second task, tested: each line below breaks the code in one way, on purpose, and the tests
# are run. Every break must make at least one test fail. The code is restored after each, and at the end.
#
# Run from the root of the repository, with nothing unstaged in the two files it changes:
#   verification/M0/P0-03-worlds-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
cal=crates/ledger-sim/src/calendar.rs
wld=crates/ledger-sim/src/world.rs
if ! git diff --quiet -- "$cal" "$wld"; then echo "unstaged changes in the files to be broken: stage or commit them first" >&2; exit 64; fi
restore() { git checkout -q -- "$cal" "$wld"; }
trap restore EXIT

missed=0; caught=0
breaks() { # description, file, the line as it is, the line broken
  local what="$1" file="$2" from="$3" to="$4" out failed
  if [ "$(grep -cF -- "$from" "$file")" != 1 ]; then echo "NOT RUN  $what (the line to break is not there exactly once)"; missed=$((missed+1)); return; fi
  FROM="$from" TO="$to" perl -0pi -e 's/\Q$ENV{FROM}\E/$ENV{TO}/' "$file"
  out="$(scripts/capped cargo test --test calendar --test world 2>&1)"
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

breaks "the day is taken by the clock of Greenwich, not of the business" "$cal" \
  'Date::from_days((instant.0 + self.offset_seconds).div_euclid(DAY))' 'Date::from_days(instant.0.div_euclid(DAY))'
breaks "every fourth year is a leap year, 2100 too" "$cal" \
  '(year % 4 == 0 && year % 100 != 0) || year % 400 == 0' 'year % 4 == 0'
breaks "the day of the anniversary does not count as a full year" "$cal" \
  'if (to.month, to.day) < (from.month, from.day) {' 'if (to.month, to.day) <= (from.month, from.day) {'
breaks "leave has no upper limit" "$wld" \
  'Ok((base + served).min(18))' 'Ok(base + served)'
breaks "the shop ignores the seed" "$wld" \
  'rng: Rng::new(seed),' 'rng: Rng::new(0),'
breaks "the office works at the weekend" "$wld" \
  'if date.weekday() > 5 {' 'if date.weekday() > 7 {'
breaks "any refusal will do for a planted case, whatever the rule named" "$wld" \
  'if actual != rule {' 'if false {'
breaks "a refusal need not be a planted case" "$wld" \
  'if command.planted.is_none() {' 'if false {'
breaks "a day ends before its own commands are counted" "$wld" \
  'while today < date {' 'while today <= date {'
breaks "the planted oversell asks for exactly what is there" "$wld" \
  'let asked = self.script.key.quantity(SHOP, &variant) + ONE;' 'let asked = self.script.key.quantity(SHOP, &variant);'

scripts/capped cargo test --test calendar --test world --quiet >/dev/null 2>&1 && echo "restored: the tests pass again on the code as it is" || { echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; }
echo "breaks caught: $caught; missed: $missed"
[ "$missed" -eq 0 ] || exit 2
exit 1
