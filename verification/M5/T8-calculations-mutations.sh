#!/usr/bin/env bash
# The tests of M5's task 8, tested: each line below breaks, on purpose, rate tables and calculations: rows that never
# overlap and close when another takes over, a formula that reads only what it declares, the version chosen by date,
# an effective field read as of the day and a fact as known now, a lookup with no row never taken as zero, rounding,
# and the derivation naming what the value read. Then the calculation tests are run, at the gate and through the real
# service. Every break must make at least one of them fail. The files are restored after each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the files it changes:
#   verification/M5/T8-calculations-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
E=crates/ledger-expr/src/eval.rs
C=crates/ledger-control/src/calculations.rs
H=crates/ledger-gate/src/handlers/calculations.rs
M=migrations/0028_calculations.sql
# task 9 replaced calculation_context: its breaks of what a value reads are on the function as it now runs
M9=migrations/0029_recheck.sql
files="$E $C $H $M $M9"
for f in $files; do
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
# not `cargo test -q`: it prints no "test <name> ... FAILED" line (found in M5, task 1)
run_tests() {
  if ! scripts/capped cargo build -q -p tql >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p ledger-gate --test calculations --no-run >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p ledgerd --test calculations --no-run >/dev/null 2>&1; then echo "NOBUILD"; return; fi
  scripts/capped cargo test -p ledger-gate --test calculations --no-fail-fast 2>&1 | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
  scripts/capped cargo test -p ledgerd --test calculations --no-fail-fast 2>&1 | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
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

breaks "two rows of the same keys may cover the same day" $M \
  "and pg_catalog.daterange(o.valid_from, o.valid_to, '[]') && pg_catalog.daterange(new.valid_from, new.valid_to, '[]')) then" "and false) then"
breaks "the open row is not closed when another takes over" $M \
  "where r.business_id = b and r.table_code = t.code and r.keys = key_values and r.valid_to is null" "where false"
breaks "the version is not chosen by date (the latest always)" $M9 \
  "where x.business_id = b and x.code = d ->> 'calculation' and x.valid_from <= as_of" "where x.business_id = b and x.code = d ->> 'calculation' and x.version = (select max(y.version) from control.calculation y where y.business_id = b and y.code = d ->> 'calculation')"
breaks "a fact field is read as in force on the day" $M9 \
  "if f.time_kind = 'fact' then" "if false then"
breaks "an effective field is read as known now" $M9 \
  "record_ := record_ || pg_catalog.jsonb_build_object(f.name, part_custom -> f.slot);" "record_ := record_ || pg_catalog.jsonb_build_object(f.name, latest_custom -> f.slot);"
breaks "the formula is not checked against what it declares" $H \
  'inputs["formula"].as_str().unwrap_or_default(),' '"1",'
breaks "a lookup with no row is taken as zero" $C \
  '.map_err(|error| error.to_string())?;' '.unwrap_or((X::Number(Decimal::zero(0)), Vec::new()));'
breaks "the value is not rounded to its scale" $C \
  '.rounded(scale)' '.rounded(18)'
breaks "the derivation does not name the party's version it read" $H \
  '.map(|version| json!({"kind": "party_version", "id": party["id"], "version": version}))' '.filter(|_| false).map(|version| json!({"kind": "party_version", "id": party["id"], "version": version}))'
breaks "the derivation keeps none of the values it read" $H \
  '"inputs": computed.inputs,' '"inputs": {},'
breaks "the evaluator does not say which rows it read" $E \
  'if !self.read.contains(&found) {' 'if false && !self.read.contains(&found) {'

if run_tests | grep -qE '^(FAIL |NOBUILD|error: could not compile)'; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks: $caught caught, $missed missed or not run"
[ "$missed" -eq 0 ] && exit 1 || exit 2
