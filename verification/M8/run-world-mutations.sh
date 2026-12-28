#!/usr/bin/env bash
# Years of a busy shop, a day at a time (milestone M8, task 10a; cases SIM-024, SIM-032, SIM-033), tested: each line below breaks, on
# purpose, a promise of it. Every break must make at least one of the tests named in run_tests fail. The files are restored
# after each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the files it changes:
#   verification/M8/run-world-mutations.sh
# or only the breaks whose description holds some words:
#   ONLY="day" verification/M8/run-world-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
[ -f "$root/.dev/local.env" ] && . "$root/.dev/local.env"
B=crates/ledger-sim/src/world/shop_busy.rs
R=crates/ledger-sim/src/run_world.rs
files="$B $R"
for f in $files; do
  if ! git ls-files --error-unmatch -- "$f" >/dev/null 2>&1; then echo "$f is not known to git: stage it first" >&2; exit 64; fi
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
# a break that does not build proves nothing: it is counted as missed (the module's migrations are built into it)
# not `cargo test -q`: it prints no "test <name> ... FAILED" line (found in M5, task 1)
run_tests() {
  if ! scripts/capped cargo build -q -p ledgerd -p tql -p ledger-sim >/dev/null 2>&1 || ! scripts/capped cargo test -q -p ledger-sim --lib --no-run >/dev/null 2>&1 \
    || ! scripts/capped cargo test -q -p ledgerd --test busy_world --no-run >/dev/null 2>&1; then echo "NOBUILD"; return; fi
  { scripts/capped cargo test -p ledger-sim --lib --no-fail-fast -- shop_busy run_world
    scripts/capped cargo test -p ledgerd --test busy_world --no-fail-fast; } 2>&1 \
    | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
}

missed=0; caught=0; matched=0
once() { # the text is in the file exactly once (it may span lines)
  [ "$(FROM="$2" perl -0ne 'print scalar(() = /\Q$ENV{FROM}\E/g)' "$1")" = 1 ]
}
# description, file, the text as it is, the text broken; and for a break in two places, the second text as it is and
# broken
breaks() {
  local what="$1" src="$2" from="$3" to="$4" from2="${5-}" to2="${6-}" out failed
  # ONLY=<words>: run only the breaks whose description holds them
  if [ -n "${ONLY-}" ] && [[ "$what" != *"$ONLY"* ]]; then return; fi
  matched=$((matched+1))
  if ! once "$src" "$from" || { [ -n "$from2" ] && ! once "$src" "$from2"; }; then
    echo "NOT RUN  $what (the text to break is not there exactly once)"; missed=$((missed+1)); return
  fi
  FROM="$from" TO="$to" perl -0pi -e 's/\Q$ENV{FROM}\E/$ENV{TO}/' "$src"
  [ -n "$from2" ] && FROM="$from2" TO="$to2" perl -0pi -e 's/\Q$ENV{FROM}\E/$ENV{TO}/' "$src"
  if git diff --quiet -- "$src"; then echo "NOT RUN  $what (the break changed nothing)"; missed=$((missed+1)); return; fi
  out="$(run_tests)"
  restore
  if grep -qE '^(NOBUILD|error: could not compile)' <<<"$out"; then echo "NOT RUN  $what (the broken code does not build)"; missed=$((missed+1)); return; fi
  failed="$(printf '%s\n' "$out" | grep -E '^FAIL ' | sed -E 's/^FAIL +//' | sort -u)"
  if [ -n "$failed" ]; then
    caught=$((caught+1)); echo "CAUGHT   $what: $(printf '%s\n' "$failed" | wc -l) test(s) fail"; printf '%s\n' "$failed" | sed 's/^/           /'
  else
    missed=$((missed+1)); echo "MISSED   $what: no test fails"
  fi
}

breaks 'the balances are not compared' $R \
  '        &shop.balances(),' '        &record_map(&reply)?,'
breaks 'the goods of a day are not asked' $R \
  '    moved.extend(goods_of(client, &date, each)?);' '    moved.extend(day.moved.iter().filter(|(what, _)| what.contains('\''-'\'')).map(|(what, n)| (what.clone(), *n)));'
breaks 'no day is asked again' $R \
  '        report.problems = compare_again(client, &kept)?;' '        report.problems = Vec::new();'
breaks 'rows left out are taken for all' $R \
  '        (Some(false), Some(rows)) if status == 200 => Ok(rows.clone()),' '        (_, Some(rows)) if status == 200 => Ok(rows.clone()),'
breaks 'a day that differs is passed over' $R \
  '        if !report.problems.is_empty() {' '        if report.problems.len() > 99 {'
breaks 'a finished run compares nothing' $R \
  '    if let Some(day) = last.filter(|_| before == days) {' '    if let Some(day) = last.filter(|_| before > days) {'
breaks 'a command that failed is passed over' $R \
  '        Want::Recorded => status == 200,' '        Want::Recorded => status > 0,'
breaks 'any refusal will do' $R \
  '        Want::Refused(by) => status != 200 && reply["error"]["rule"]["id"].as_str() == Some(by),' '        Want::Refused(_) => status != 200,'
breaks 'what is sold and must not be passes' $R \
  '        Want::Refused(by) => status != 200 && reply["error"]["rule"]["id"].as_str() == Some(by),' '        Want::Refused(by) => status == 200 || reply["error"]["rule"]["id"].as_str() == Some(by),'
breaks 'the differences beyond ten are not counted' $R \
  '    if more > 0 {' '    if more > 99 {'
breaks 'the days before are sent again under other keys' $B \
  '        format!("busy-{}-{what}", self.seed)' '        format!("busy-{}-{}-{what}", self.seed, self.money.len())'
breaks 'in and out are netted' $B \
  '        let side = if amount > 0 { "in" } else { "out" };' '        let side = "in"; let _ = amount;'
breaks 'a pair comes back at the cost of today' $B \
  '        self.stock.restock(&pair.sku, ONE, pair.cost)?;' '        self.stock.restock(&pair.sku, ONE, pair.cost + 1)?;'
breaks 'the pairs that may come back pile up' $B \
  '                if self.may_come_back.len() > MAY_COME_BACK {' '                if self.may_come_back.len() > MAY_COME_BACK * 99 {'

breaks 'what a day moved is not compared' $R \
  '        &want,' '        &moved.clone(),'
breaks 'the state is written before the day is compared' $R \
  '        report.compared += 1;' '        report.compared += 1; keep(state, &world, shop.done())?;'

[ "$matched" -gt 0 ] || { echo "no break holds ONLY=$ONLY" >&2; exit 64; }
if run_tests | grep -qE '^(FAIL |NOBUILD|error: could not compile)'; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks: $caught caught, $missed missed or not run"
[ "$missed" -eq 0 ] && exit 1 || exit 2
