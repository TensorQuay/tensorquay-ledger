#!/usr/bin/env bash
# A shop that has sold before its first day (milestone M8), tested: each line below breaks, on purpose, a promise of it. Every break
# must make at least one of the tests named in run_tests fail. The files are restored after each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the files it changes:
#   verification/M8/before-the-first-day-mutations.sh
# or only the breaks whose description holds some words:
#   ONLY="its fee" verification/M8/before-the-first-day-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
[ -f "$root/.dev/local.env" ] && . "$root/.dev/local.env"
M=crates/ledger-mod-sales/migrations/0016_before_the_first_day.sql
P=crates/ledger-mod-sales/src/payouts.rs
O=crates/ledger-mod-sales/src/orders.rs
files="$M $P $O"
for f in $files; do
  if ! git ls-files --error-unmatch -- "$f" >/dev/null 2>&1; then echo "$f is not known to git: stage it first" >&2; exit 64; fi
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
# a break that does not build proves nothing: it is counted as missed (the module's migrations are built into it)
# not `cargo test -q`: it prints no "test <name> ... FAILED" line (found in M5, task 1)
run_tests() {
  if ! scripts/capped cargo test -q -p ledgerd --test platform_files --no-run >/dev/null 2>&1; then echo "NOBUILD"; return; fi
  scripts/capped cargo test -p ledgerd --test platform_files --no-fail-fast 2>&1 \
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

breaks 'an old order is booked' $O \
  'if let Some(day) = at.as_ref().and_then(|at| first["before"].get(at)) {' \
  'if let Some(day) = at.as_ref().and_then(|at| first["after"].get(at)) {'
breaks 'an order goes by the first shelf of all' $O \
  '"location": mapping.fixed.get("location").map(|place| place.trim())' \
  '"place": mapping.fixed.get("location").map(|place| place.trim())'
breaks 'a shelf is found only by its code as it is written' $M \
  'pg_catalog.upper(a.code) = pg_catalog.upper(place)))' \
  'a.code = place)))'
breaks 'the day of Greenwich, not the shop'\''s: orders' $M \
  'select distinct x.word, (x.word::timestamptz at time zone zone)::date as day' \
  'select distinct x.word, (x.word::timestamptz at time zone '\''UTC'\'')::date as day'
breaks 'the first day itself is before the first day' $M \
  'where w.day < first;' \
  'where w.day <= first;'
breaks 'a shop that ran already begins with a forgotten article' $M \
  'and d.doc_type in ('\''sale'\'', '\''invoice'\'')' \
  'and d.doc_type in ('\''none'\'')'
breaks 'a sale entered since makes it a shop that ran already' $M \
  'and d.id < shelf.entry_id and d.doc_type in' \
  'and d.doc_type in'
breaks 'an opening that was undone tells the first day' $M \
  'and not exists (select 1 from kernel.entry u where u.business_id = e.business_id and' \
  'and not exists (select 1 from kernel.entry u where false and'
breaks 'every paper of the shop is read for its first day' $M \
  'and d.id < shelf.entry_id and d.doc_type in' \
  'and (d.id < shelf.entry_id or pg_catalog.length(d.number) = 0) and d.doc_type in'
breaks 'every opening is read on an ordinary day' $M \
  'if one is null or since >= one then' \
  'if one is null then'
breaks 'last week'\''s row is asked about' $M \
  '             and not x.early' \
  '             and true'
breaks 'its fee is a cost of this week' $M \
  ''\''amount'\'', kernel.sale_money(amount - fee), '\''fee'\'', '\''0.00'\'')' \
  ''\''note'\'', '\'''\'')'
breaks 'its fee isn'\''t kept with the row' $M \
  'fee := case when early then kernel.sale_minor(given -> (line - 1) ->> '\''fee'\'', '\''fee'\'')' \
  'fee := case when early then 0'
breaks 'an old charge and its refund since come to nothing' $M \
  't.order_ref is not null and not t.early' \
  't.order_ref is not null'
breaks 'nobody hears that what was owed isn'\''t in the books' $M \
  '     and not mod_sales.owed_opened() then' \
  '     and false then'
breaks 'what was owed is asked for though it is in the books' $M \
  '     and not mod_sales.owed_opened() then' \
  '     and true then'
breaks 'the task doesn'\''t say what to post' $M \
  'if asked is not null and exists (' \
  'if false and exists ('
breaks 'the preview asks about last week'\''s rows' $P \
  '.is_some_and(|at| first["before"].get(&at).is_some())' \
  '.is_some_and(|at| first["after"].get(&at).is_some())'
breaks 'the preview counts an old charge with its refund' $P \
  '&& !early(&cells.group.rows[at].1)' \
  '&& !cells.group.rows[at].1.is_empty()'
breaks 'the preview is silent about what was owed' $P \
  'if first["owed"] != true {' \
  'if first["owed"] == "no" {'
breaks 'last week'\''s payout is in the bank twice' $P \
  '.filter(|first| paid_on.as_str() < *first)' \
  '.filter(|first| paid_on.is_empty() && !first.is_empty())'

[ "$matched" -gt 0 ] || { echo "no break holds ONLY=$ONLY" >&2; exit 64; }
if run_tests | grep -qE '^(FAIL |NOBUILD|error: could not compile)'; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks: $caught caught, $missed missed or not run"
[ "$missed" -eq 0 ] && exit 1 || exit 2
