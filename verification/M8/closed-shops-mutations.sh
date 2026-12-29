#!/usr/bin/env bash
# A shop closes empty and stays empty (milestone M8), tested: each line below breaks, on
# purpose, a promise of it. Every break must make at least one of the tests named in run_tests fail. The files are restored after
# each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the files it changes:
#   verification/M8/closed-shops-mutations.sh
# or only the breaks whose description holds some words:
#   ONLY="closed shop" verification/M8/closed-shops-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
[ -f "$root/.dev/local.env" ] && . "$root/.dev/local.env"
K=migrations/0088_closed_shops.sql
M=crates/ledger-mod-stock/migrations/0006_closed_shops.sql
L=crates/ledger-mod-stock/src/low.rs
# its function is restated by the change after this one
L0112=migrations/0112_closed_shops_sales.sql
files="$K $M $L $L0112"
for f in $files; do
  if ! git ls-files --error-unmatch -- "$f" >/dev/null 2>&1; then echo "$f is not known to git: stage it first" >&2; exit 64; fi
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
# a break that does not build proves nothing: it is counted as missed (the module's migrations are built into it)
# not `cargo test -q`: it prints no "test <name> ... FAILED" line (found in M5, task 1)
run_tests() {
  if ! scripts/capped cargo test -q -p ledgerd --test closed_shops --test reach --no-run >/dev/null 2>&1; then
    echo "NOBUILD"; return
  fi
  { scripts/capped cargo test -p ledgerd --test closed_shops --no-fail-fast
    scripts/capped cargo test -p ledgerd --test reach -- a_shop_that_closes; } 2>&1 \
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

breaks 'a shop closes with goods in it' $K \
  '  if goods.n > 0 then' \
  '  if false then'
breaks 'less than none counts as empty' $K \
  'having pg_catalog.sum(k.quantity_posted) <> 0) h;' \
  'having pg_catalog.sum(k.quantity_posted) > 0) h;'
breaks 'the rest is not said' $K \
  "case when goods.n > 5 then" \
  "case when false then"
breaks 'a hold under another paper is not seen' $K \
  'where l.business_id = b and l.entry_id = e.id and a.org_unit_id = closing.id));' \
  'where l.business_id = b and l.entry_id = e.id and false));'
breaks 'goods go into a closed shop' $L0112 \
  "    if the_unit.status = 'closed' then" \
  '    if false then'
breaks 'a shop closes while it is counted' $M \
  "d.status = 'open'" \
  "d.status = 'none'"
breaks 'a shop closes with goods on their way to it' $M \
  "d.status = 'in_transit'" \
  "d.status = 'none'"
breaks 'what left a shop keeps it open' $M \
  'a.id = t.to_account_id and' \
  'a.id in (t.to_account_id, t.from_account_id) and'
breaks 'goods are sent to a closed shop' $M \
  "  if goes_to.status = 'closed' then" \
  '  if false then'

breaks 'a closed shop asks for goods' $M \
  "as closed," \
  "and false as closed,"
breaks 'the task of a closed shop stays open' $L \
  '            if row["closed"] == true {' \
  '            if row["closed"] == true && row["task"].is_null() {'
breaks 'below none the wrong way out is shown' $K \
  'case when goods.short then' \
  'case when false then'
breaks 'who owes a closed shop is not told' $K \
  "case when unpaid > 0 then" \
  "case when unpaid > 99 then"

breaks 'what waits in a closed shop is not told' $K \
  'and closing.id::text = any (p.units);' \
  'and false;'

[ "$matched" -gt 0 ] || { echo "no break holds ONLY=$ONLY" >&2; exit 64; }
if run_tests | grep -qE '^(FAIL |NOBUILD|error: could not compile)'; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks: $caught caught, $missed missed or not run"
[ "$missed" -eq 0 ] && exit 1 || exit 2
