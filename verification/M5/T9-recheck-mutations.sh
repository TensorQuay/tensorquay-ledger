#!/usr/bin/env bash
# The tests of M5's task 9, tested: each line below breaks, on purpose, a value over its period in parts, the recheck
# (due after a change, adjusting by the difference and naming its cause, keep, flag, never repeating itself) and
# explain. Then the recheck and calculation tests are run, at the gate and through the real service with its job.
# Every break must make at least one of them fail. The files are restored after each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the files it changes:
#   verification/M5/T9-recheck-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
C=crates/ledger-control/src/calculations.rs
H=crates/ledger-gate/src/handlers/calculations.rs
M=migrations/0029_recheck.sql
# the fix after task 9: what was posted for a value is read after its lock, in 0030
M30=migrations/0030_recheck_lock.sql
files="$C $H $M $M30"
for f in $files; do
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
# not `cargo test -q`: it prints no "test <name> ... FAILED" line (found in M5, task 1)
run_tests() {
  if ! scripts/capped cargo build -q -p tql >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p ledger-gate --test calculations --test recheck --no-run >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p ledgerd --test recheck --no-run >/dev/null 2>&1; then echo "NOBUILD"; return; fi
  scripts/capped cargo test -p ledger-gate --test recheck --test calculations --no-fail-fast 2>&1 | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
  scripts/capped cargo test -p ledgerd --test recheck --no-fail-fast 2>&1 | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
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

breaks "the parts are not weighted by their days" $C \
  '.times(Decimal::new(i128::from(days), 0).map_err(number_error)?)' '.times(Decimal::new(365, 0).map_err(number_error)?)'
breaks "a version taking effect does not cut the period" $M \
  "from kernel.party_version v where v.business_id = b and v.party_id = party_id" "from kernel.party_version v where false"
breaks "a new version of a party makes no recheck due" $M \
  "if exists (select 1 from control.derivation x where x.business_id = new.business_id and x.party_id = new.party_id) then" "if false then"
breaks "a row closing makes no recheck due" $M \
  "if old.valid_to is null and new.valid_to is not null" "if false and new.valid_to is not null"
breaks "the adjustment posts the new value, not the difference" $H \
  '&(change.difference.clone(), change.negated.clone()),' '&(computed.value.to_string(), computed.value.negated().to_string()),'
breaks "a zero difference is still written" $H \
  'let what = if change.zero {' 'let what = if change.zero && false {'
breaks "what was posted so far counts the first value only (a recheck repeats itself)" $M30 \
  "where a.business_id = b and (a.id = (first #>> '{}')::uuid or a.adjusts_id = (first #>> '{}')::uuid)));" "where a.business_id = b and a.id = (first #>> '{}')::uuid));"
breaks "keep adjusts" $H \
  'Some("adjust") => {' 'Some("adjust") | Some("keep") => {'
breaks "a flag opens a second task while one is open" $M \
  "if open_id is not null then" "if false then"
breaks "an adjustment does not name its cause" $H \
  'Some((&value["first"], &value["cause"])),' 'Some((&value["first"], &Value::Null)),'
breaks "explain names the latest version, not the one that made the value" $M \
  "where c.business_id = b and c.code = x.calculation_code and c.version = x.version" "where c.business_id = b and c.code = x.calculation_code and c.version = (select max(v.version) from control.calculation v where v.business_id = b and v.code = x.calculation_code)"

if run_tests | grep -qE '^(FAIL |NOBUILD|error: could not compile)'; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks: $caught caught, $missed missed or not run"
[ "$missed" -eq 0 ] && exit 1 || exit 2
