#!/usr/bin/env bash
# What a closed shop has sold (milestone M8), tested: each line below breaks, on
# purpose, a promise of it. Every break must make at least one of the tests named in run_tests fail. The files are restored after
# each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the files it changes:
#   verification/M8/closed-shops-sales-mutations.sh
# or only the breaks whose description holds some words:
#   ONLY="closed shop" verification/M8/closed-shops-sales-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
[ -f "$root/.dev/local.env" ] && . "$root/.dev/local.env"
K=migrations/0112_closed_shops_sales.sql
S=crates/ledger-mod-sales/migrations/0014_closed_shops.sql
A=crates/ledger-mod-sales/migrations/0002_sales.sql
O=crates/ledger-mod-stock/migrations/0005_open.sql
files="$K $S $A $O"
for f in $files; do
  if ! git ls-files --error-unmatch -- "$f" >/dev/null 2>&1; then echo "$f is not known to git: stage it first" >&2; exit 64; fi
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
# a break that does not build proves nothing: it is counted as missed (the module's migrations are built into it)
# not `cargo test -q`: it prints no "test <name> ... FAILED" line (found in M5, task 1)
run_tests() {
  if ! scripts/capped cargo build -q -p ledgerd -p tql >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p ledgerd --test reach --no-run >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p ledger-gate --test structure --no-run >/dev/null 2>&1; then
    echo "NOBUILD"; return
  fi
  { scripts/capped cargo test -p ledgerd --test reach --no-fail-fast -- closed_shop every_command_with_a_location
    scripts/capped cargo test -p ledger-gate --test structure -- org_015; } 2>&1 \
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

breaks 'a closed shop'\''s sale is found by nobody else' $K \
  'and kernel.unit_closed(d.org_unit_id) is not null)) then' \
  'and false)) then'
breaks 'an open shop'\''s sale is found by everybody' $K \
  'and kernel.unit_closed(d.org_unit_id) is not null)) then' \
  'and true)) then'
breaks 'it is found by the key of the command too' $K \
  "(d.doc_type in ('sale', 'invoice') and pg_catalog.upper(d.number) = pg_catalog.upper(name)" \
  "(d.doc_type in ('sale', 'invoice') and true"
breaks 'the refund is the business'\''s paper, not the shop'\''s that takes the goods' $K \
  "      lands := (kernel.stock_location(r ->> 'location')).org_unit_id;" \
  '      lands := kernel.root_unit(b);'
breaks 'goods back with no place named' $K \
  '    elsif restock then' \
  '    elsif false then'
breaks 'the refund still asks the rights of the closed shop' $S \
  "    if paper.closed and command in ('refund.record', 'exchange.record') then" \
  '    if false then'
breaks 'without a place anybody may' $S \
  "      return case when pg_catalog.cardinality(units) > 0 then units" \
  "      return case when true then units"
breaks 'a payment stands in the closed unit' $K \
  "'unit', kernel.open_above(invoice.org_unit_id), 'party', owing.party," \
  "'unit', invoice.org_unit_id, 'party', owing.party,"
breaks 'the closed unit is not named' $K \
  "jsonb_build_object('closed_unit', kernel.unit_closed(invoice.org_unit_id))" \
  "jsonb_build_object('closed_unit', null)"
breaks 'a void has no way on' $K \
  '  if kernel.unit_closed(invoice.org_unit_id) is not null and' \
  '  if false and'
breaks 'a unit opens under a closed one' $K \
  '  if above is not null then' \
  '  if false then'
breaks 'since when it was closed is another'\''s' $K \
  "e.command = 'unit.close' and e.result ->> 'id' = opening.id::text" \
  "e.command = 'unit.close'"
breaks 'a close of a closed one counts' $K \
  '   order by e.seq limit 1;' \
  '   order by e.seq desc limit 1;'
breaks 'the first close of all counts' $K \
  "o.command = 'unit.open' and" \
  "o.command = 'unit.never' and"
breaks 'a refund doesn'\''t name the closed shop' $K \
  "jsonb_build_object('closed_unit', closed))" \
  "jsonb_build_object('closed_unit', null))"
breaks 'an exchange doesn'\''t name it' $K \
  "jsonb_build_object('closed_unit', refunded -> 'closed_unit'))" \
  "jsonb_build_object('closed_unit', null))"
breaks 'a unit that is open is opened again' $K \
  "  if opening.status = 'open' then" \
  '  if false then'

breaks 'a charge alone asks for a place' $K \
  '  restock := restock and goods > 0;' \
  '  goods := goods + 0;'
breaks 'a sale lands nowhere, whatever place it names' $A \
  "                           and pg_catalog.upper(a.code) = pg_catalog.upper(m ->> 'location')" \
  "                           and false"
breaks 'an opening lands nowhere, whatever places it names' $O \
  '   where a.org_unit_id is not null' \
  '   where false'

[ "$matched" -gt 0 ] || { echo "no break holds ONLY=$ONLY" >&2; exit 64; }
if run_tests | grep -qE '^(FAIL |NOBUILD|error: could not compile)'; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks: $caught caught, $missed missed or not run"
[ "$missed" -eq 0 ] && exit 1 || exit 2
