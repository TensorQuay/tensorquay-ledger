#!/usr/bin/env bash
# The tests of M8's task 1a tested: each line below breaks, on purpose, how the answer key values stock at average cost
# (design m8-shop-track.md, section 4.3; decision 0016). Each break is tested by ledger-sim's valuation tests. Every
# break must make at least one of them fail. The file is restored after each.
#
# Run from the root of the repository, with nothing unstaged in the file it changes:
#   CARGO_BUILD_JOBS=8 verification/M8/T1a-key-valuation-mutations.sh
# No database is needed. It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break
# went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
V=crates/ledger-sim/src/valuation.rs
files="$V"
for f in $files; do
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
# not `cargo test -q`: it prints no "test <name> ... FAILED" line (found in M5, task 1)
failed_of() { sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'; }
run_key() {
  if ! scripts/capped cargo test -q -p ledger-sim --test valuation --no-run >/dev/null 2>&1; then echo "NOBUILD"; return; fi
  scripts/capped cargo test -p ledger-sim --test valuation --no-fail-fast 2>&1 | failed_of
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

runner=key
breaks "the average truncated, not rounded half away from zero" $V \
  '        (n + half) / d' \
  '        n / d'
breaks "the last units cost the average, not what is left" $V \
  '                book.value + cost_of(average, beyond)?' \
  '                cost_of(average, quantity)?'
breaks "a receipt covers nothing sold below zero" $V \
  '            correction = share - cost_of(sold_at, covered)?;' \
  '            correction = share - share + 0 * cost_of(sold_at, covered)?;'
breaks "a receipt covers all its units, not only the missing ones" $V \
  '            let covered = quantity.min(missing);' \
  '            let covered = quantity.max(missing);'
breaks "at zero on hand, a cost other than the last receipt's" $V \
  '                book.last_receipt' \
  '                book.last_receipt.map(|cost| cost + 1)'
breaks "the first receipt's cost kept for good" $V \
  '        book.last_receipt = Some(unit);' \
  '        book.last_receipt = book.last_receipt.or(Some(unit));'
breaks "a restock puts back half its sale's cost" $V \
  '            .add(quantity, cost)' \
  '            .add(quantity, cost / 2)'
breaks "a sale of nothing taken" $V \
  '        if quantity <= 0 {' \
  '        if quantity < 0 {'

echo "caught $caught, missed $missed"
[ "$missed" -eq 0 ] && exit 1
exit 2
