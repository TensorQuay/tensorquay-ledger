#!/usr/bin/env bash
# The tests of M8's task 1, second and third parts, tested: each line below breaks, on purpose, the world `shop-small`
# and its planted cases (design m8-shop-track.md, sections 3.2 and 3.5). Each break is tested by ledger-sim's
# shop_small tests. Every break must make at least one of them fail. The file is restored after each.
#
# Run from the root of the repository, with every file it changes known to git and nothing unstaged in it:
#   CARGO_BUILD_JOBS=8 verification/M8/T1b-shop-small-mutations.sh
# No database is needed. It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break
# went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
W=crates/ledger-sim/src/world/shop_small.rs
files="$W"
for f in $files; do
  # restore is `git checkout`: a file git does not know would keep its break (found in task 1a)
  if ! git ls-files --error-unmatch -- "$f" >/dev/null 2>&1; then echo "$f is not known to git: stage it first" >&2; exit 64; fi
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
# not `cargo test -q`: it prints no "test <name> ... FAILED" line (found in M5, task 1)
failed_of() { sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'; }
run_world() {
  if ! scripts/capped cargo test -q -p ledger-sim --test shop_small --no-run >/dev/null 2>&1; then echo "NOBUILD"; return; fi
  scripts/capped cargo test -p ledger-sim --test shop_small --no-fail-fast 2>&1 | failed_of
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

runner=world
# the shop
breaks "GST added on top of the price, not included in it" $W \
  '    rounded(gross * percent, 100 + percent)' \
  '    rounded(gross * percent, 100)'
breaks "GST truncated, not rounded" $W \
  '    (n + d / 2) / d' \
  '    n / d'
breaks "a sale costed at the style's usual cost, not the key's average" $W \
  '                    cost: stock.sell(code, pairs * ONE)?,' \
  '                    cost: pairs * usual_cost(style) + 0 * stock.sell(code, pairs * ONE)?,'
breaks "a delivery's cost never varies" $W \
  '            let cost = usual_cost(style) * (90 + below(&mut self.rng, 21)) / 100;' \
  '            let cost = usual_cost(style) + 0 * below(&mut self.rng, 21);'
breaks "a delivery valued at one pair a size" $W \
  '                value += pairs * cost;' \
  '                value += cost;'
breaks "no style is delivered again" $W \
  '            if left >= REORDER_AT * ONE {' \
  '            if date > self.setup.first_day || left >= REORDER_AT * ONE {'
breaks "every sale paid in cash" $W \
  '        METHODS[usize::try_from(below(&mut self.rng, 3)).unwrap_or(0)]' \
  '        METHODS[usize::try_from(below(&mut self.rng, 3)).unwrap_or(0) * 0]'
breaks "fewer sales a day" $W \
  '        let sales = 28 + below(&mut shop.rng, 5);' \
  '        let sales = 20 + below(&mut shop.rng, 5);'
breaks "a style's sizes not all delivered on the first day" $W \
  '                let pairs = FULL - self.stock.on_hand(&code) / ONE;' \
  '                let pairs = if size == 45 { 0 } else { FULL - self.stock.on_hand(&code) / ONE };'
breaks "a refund puts its pair back at today's average, not its sale's cost" $W \
  '            .restock(&line.code, line.pairs * ONE, line.cost)?' \
  '            .restock(&line.code, line.pairs * ONE, self.stock.average(&line.code).unwrap_or(line.cost))?'
# the planted cases
breaks "SIM-010: the first of the two sales a second earlier" $W \
  '        self.sell(at, &[(code.clone(), 1)])?;' \
  '        self.sell(Instant(at.0 - 1), &[(code.clone(), 1)])?;'
breaks "SIM-011: the back-dated sale dated its own day" $W \
  '        let dated = zone.at(zone.date_of(at).plus(-1), 15, 0, 0)?;' \
  '        let dated = zone.at(zone.date_of(at).plus(0), 15, 0, 0)?;'
breaks "SIM-012: the larger sizes not dearer" $W \
  '    4_000 + 500 * i64::from(style * 7 % 17) + if size >= LARGE { 500 } else { 0 }' \
  '    4_000 + 500 * i64::from(style * 7 % 17) + if size >= LARGE { 0 } else { 0 }'
# "back at today's average" is no break here: the exchange comes before any style is delivered again, so today's
# average is still the sale's (it went unnoticed, rightly; found in the first run)
breaks "SIM-012: the exchanged pair back at twice its sale's cost" $W \
  '        if self.stock.restock(&old.code, ONE, old.cost)? != 0 {' \
  '        if self.stock.restock(&old.code, ONE, 2 * old.cost)? != 0 {'
breaks "SIM-013: a refund under the limit taken for one over it" $W \
  '            .filter(|(_, sold)| sold.open && sold.date < date && sold.takings() > REFUND_LIMIT)' \
  '            .filter(|(_, sold)| sold.open && sold.date < date && sold.takings() > 0)'
breaks "SIM-014: the count finds two pairs missing" $W \
  '        let counted = self.stock.on_hand(&code) / ONE - 1;' \
  '        let counted = self.stock.on_hand(&code) / ONE - 2;'
breaks "SIM-015: the change announced on its own day" $W \
  'const ANNOUNCED_ON: u32 = 5;' \
  'const ANNOUNCED_ON: u32 = 8;'
breaks "SIM-015: the new rate never applied" $W \
  '            NEW_GST_PERCENT' \
  '            GST_PERCENT'

echo "caught $caught, missed $missed"
[ "$missed" -eq 0 ] && exit 1
exit 2
