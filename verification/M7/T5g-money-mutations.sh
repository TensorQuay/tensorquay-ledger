#!/usr/bin/env bash
# The tests of M7's task 5g tested: each line below breaks, on purpose, how money enters a business measure (design
# m7-shared-services.md, "Task 5g in detail: a business measure over money, in its currency"). Each break is tested by
# ledger-control's tests, the gate's measure tests, and the pack's margin through the running service and tql. Every
# break must make at least one of them fail. The file is restored after each.
#
# Run from the root of the repository, with Docker and the development database up, and nothing unstaged in the file
# it changes:
#   CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=8 verification/M7/T5g-money-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
[ -f "$root/.dev/local.env" ] && . "$root/.dev/local.env"
C=crates/ledger-control/src/reports.rs
files="$C"
for f in $files; do
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
# not `cargo test -q`: it prints no "test <name> ... FAILED" line (found in M5, task 1)
failed_of() { sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'; }
run_money() {
  if ! scripts/capped cargo test -q -p ledger-control --test reports --no-run >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p ledger-gate --test field_measures --test measures --no-run >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p ledgerd --test packs --no-run >/dev/null 2>&1 \
     || ! scripts/capped cargo build -q -p tql -p ledgerd >/dev/null 2>&1; then echo "NOBUILD"; return; fi
  scripts/capped cargo test -p ledger-control --test reports --no-fail-fast 2>&1 | failed_of
  scripts/capped cargo test -p ledger-gate --test measures --test field_measures --no-fail-fast 2>&1 | failed_of
  scripts/capped cargo test -p ledgerd --test packs --no-fail-fast 2>&1 | failed_of
}

missed=0; caught=0
breaks() { # description, file, the text as it is (one line), the text broken; run by $runner
  local what="$1" src="$2" from="$3" to="$4" out failed
  if [ "$(grep -cF -- "$from" "$src")" != 1 ]; then echo "NOT RUN  $what (the text to break is not there exactly once)"; missed=$((missed+1)); return; fi
  FROM="$from" TO="$to" perl -0pi -e 's/\Q$ENV{FROM}\E/$ENV{TO}/' "$src"
  if git diff --quiet -- "$src"; then echo "NOT RUN  $what (the break changed nothing)"; missed=$((missed+1)); return; fi
  out="$(run_$runner)"
  restore
  # a break that does not build proves nothing
  if grep -qE '^(NOBUILD|error: could not compile)' <<<"$out"; then echo "NOT RUN  $what (the broken code does not build)"; missed=$((missed+1)); return; fi
  failed="$(printf '%s\n' "$out" | grep -E '^FAIL ' | sed -E 's/^FAIL +//' | sort -u)"
  if [ -n "$failed" ]; then
    caught=$((caught+1)); echo "CAUGHT   $what: $(printf '%s\n' "$failed" | wc -l) test(s) fail"; printf '%s\n' "$failed" | sed 's/^/           /'
  else
    missed=$((missed+1)); echo "MISSED   $what: no test fails"
  fi
}



runner=money
breaks "money enters a business measure as minor units" $C \
  '            let read = if kinds.get(code.as_str()) == Some(&ValueKind::Money) {' \
  '            let read = if kinds.get(code.as_str()) == Some(&ValueKind::Quantity) {'
breaks "money converted by a fixed hundred" $C \
  '                major_units(text, crate::currencies::minor_unit(currency)).ok_or_else(|| {' \
  '                major_units(text, 2).ok_or_else(|| {'
breaks "a count divided as if money" $C \
  '            let read = if kinds.get(code.as_str()) == Some(&ValueKind::Money) {' \
  '            let read = if matches!(kinds.get(code.as_str()), Some(ValueKind::Money | ValueKind::Number)) {'
breaks "a row without its currency read at two places" $C \
  '                let currency = currency.ok_or_else(|| {' \
  '                let currency = currency.or(Some("SGD")).ok_or_else(|| {'
breaks "the base money measure converted too" $C \
  '                    (Some(text), Some(ValueKind::Money | ValueKind::Number)) => text' \
  '                    (Some(text), Some(ValueKind::Money)) => Value::String(major_units(text, 2).unwrap_or_default()), (Some(text), Some(ValueKind::Number)) => text'

echo
echo "$caught caught, $missed missed or not run"
[ "$missed" = 0 ] && exit 1 || exit 2
