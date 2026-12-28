#!/usr/bin/env bash
# What was sold before its delivery was entered (milestone M8), tested: each line below breaks, on purpose, a promise of it. What it cost
# more or less stands on the day it was sold, adds up to the cent, and has no paper of its own.
# Every break must make at least one of the tests named in run_tests fail. The files are restored after each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the files it changes:
#   verification/M8/cost-on-its-day-mutations.sh
# or only the breaks whose description holds some words:
#   ONLY="day" verification/M8/cost-on-its-day-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
[ -f "$root/.dev/local.env" ] && . "$root/.dev/local.env"
K=migrations/0103_cost_on_its_day.sql
M=crates/ledger-mod-stock/migrations/0013_cost_on_its_day.sql
files="$K $M"
for f in $files; do
  if ! git ls-files --error-unmatch -- "$f" >/dev/null 2>&1; then echo "$f is not known to git: stage it first" >&2; exit 64; fi
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
# a break that does not build proves nothing: it is counted as missed (the module's migrations are built into it)
# not `cargo test -q`: it prints no "test <name> ... FAILED" line (found in M5, task 1)
run_tests() {
  if ! scripts/capped cargo build -q -p ledgerd -p tql -p ledger-sim >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p ledgerd --test earlier_delivery --no-run >/dev/null 2>&1; then
    echo "NOBUILD"; return
  fi
  scripts/capped cargo test -p ledgerd --test earlier_delivery --no-fail-fast 2>&1 \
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

breaks 'what is settled stands on the delivery'\''s day' $K \
  '      if vl.values_how = '\''receipt'\'' then' \
  '      if vl.values_how = '\''settled'\'' then'
breaks 'what was sold before the delivery'\''s day has a day of its own' $K \
  'm.at > $5 and (m.at at time zone b.time_zone)::date > ($5 at time zone b.time_zone)::date' \
  'm.at > $5'
breaks 'a delivery covers the last that went without' $K \
  'greatest(least(k.upto - ($2 - b.covered), b.covered), 0) as with_it' \
  'greatest(least(k.upto, b.covered), 0) as with_it'
breaks 'each part is rounded by itself' $K \
  'pg_catalog.round($4 * r.with_it / r.covered) - pg_catalog.round($4 * r.before_it / r.covered) as part' \
  'pg_catalog.round($4 * (r.with_it - r.before_it) / r.covered) as part'
breaks 'a sale undone is settled' $K \
  'r.business_id = b.id and r.reverses_entry_id = e.id)' \
  'r.business_id = b.id and r.reverses_entry_id = e.id and false)'
breaks 'the goods keep less than the delivery'\''s whole' $K \
  'set amount_minor = t.amount_minor + later where' \
  'set amount_minor = t.amount_minor where'
breaks 'the settling'\''s entry has the delivery'\''s paper' $K \
  ''\''posted'\'', part.at, null) returning id' \
  ''\''posted'\'', part.at, doc.id) returning id'
breaks 'the settling stands in no shop' $K \
  '      order by e.id desc limit 1),' \
  '      and false order by e.id desc limit 1),'
breaks 'what is taken back stands in no shop' $K \
  'e.id = new.reverses_entry_id),' \
  'e.id = new.reverses_entry_id and false),' \
  '      order by e.id desc limit 1),' \
  '      and new.reverses_entry_id is null order by e.id desc limit 1),'
breaks 'a delivery with a settling cannot be undone' $K \
  'if vq is null or (vq = 0 and not entry ? '\''reverses_entry_id'\'') then' \
  'if vq is null or vq = 0 then'
breaks 'the answer names one day of several' $M \
  'distinct (e.effective_at at time zone x.time_zone)::date) > 1' \
  'distinct (e.effective_at at time zone x.time_zone)::date) > 99'
breaks 'a sale given back is settled' $K \
  'and l.values_quantity > 0' \
  'and l.values_quantity is null'

[ "$matched" -gt 0 ] || { echo "no break holds ONLY=$ONLY" >&2; exit 64; }
if run_tests | grep -qE '^(FAIL |NOBUILD|error: could not compile)'; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks: $caught caught, $missed missed or not run"
[ "$missed" -eq 0 ] && exit 1 || exit 2
