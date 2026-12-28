#!/usr/bin/env bash
# The stock of the first day (milestone M8; IMP-020's command), tested: each line below breaks, on purpose, a promise of it.
# It comes in once for each variant at each location, with its cost; goods counted before stock had a cost get the cost of
# what is there, and nothing moves. Every break must make at least one of the tests named in run_tests fail. The files are
# restored after each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the files it changes:
#   verification/M8/stock-open-mutations.sh
# or only the breaks whose description holds some words:
#   ONLY="shelf" verification/M8/stock-open-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
[ -f "$root/.dev/local.env" ] && . "$root/.dev/local.env"
K=migrations/0076_stock_open.sql
N=crates/ledger-mod-stock/migrations/0005_open.sql
L=crates/ledger-mod-stock/src/lib.rs
U=crates/ledger-mod-stock/src/uncosted.rs
A=crates/ledger-mod-sales/src/lib.rs
W=crates/ledger-mod-stock/src/low.rs
J=migrations/0086_undo_by_number.sql
# task 9b restates these functions: their breaks are made where they are now
PK=migrations/0091_platform_files.sql
PS=crates/ledger-mod-stock/migrations/0008_files.sql
# restated where a cost got its own day (M8)
L0103=migrations/0103_cost_on_its_day.sql
# restated where what an undoing leaves is put right (M8)
L0104=migrations/0104_undone_goods.sql
files="$L0104 $L0103 $K $N $L $U $A $W $J $PK $PS"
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
     || ! scripts/capped cargo test -q -p ledgerd --test shop_from_nothing --test stock --no-run >/dev/null 2>&1; then
    echo "NOBUILD"; return
  fi
  scripts/capped cargo test -p ledgerd --test stock --test shop_from_nothing --no-fail-fast 2>&1 \
    | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
}

missed=0; caught=0
once() { # the text is in the file exactly once (it may span lines)
  [ "$(FROM="$2" perl -0ne 'print scalar(() = /\Q$ENV{FROM}\E/g)' "$1")" = 1 ]
}
# description, file, the text as it is, the text broken; and for a break in two places, the second text as it is and
# broken
breaks() {
  local what="$1" src="$2" from="$3" to="$4" from2="${5-}" to2="${6-}" out failed
  # ONLY=<words>: run only the breaks whose description holds them
  if [ -n "${ONLY-}" ] && [[ "$what" != *"$ONLY"* ]]; then return; fi
  if ! once "$src" "$from" || { [ -n "$from2" ] && ! once "$src" "$from2"; }; then
    echo "NOT RUN  $what (the text to break is not there exactly once)"; missed=$((missed+1)); return
  fi
  FROM="$from" TO="$to" perl -0pi -e 's/\Q$ENV{FROM}\E/$ENV{TO}/' "$src"
  [ -n "$from2" ] && FROM="$from2" TO="$to2" perl -0pi -e 's/\Q$ENV{FROM}\E/$ENV{TO}/' "$src"
  if git diff --quiet -- "$src"; then echo "NOT RUN  $what (the break changed nothing)"; missed=$((missed+1)); return; fi
  out="$(run_tests)"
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

breaks 'stock is opened after it has moved' $PK \
  '    elsif not never and exists (select 1 from kernel.entry_line l join kernel.entry e on e.business_id = l.business_id and e.id = l.entry_id' \
  '    elsif false and exists (select 1 from kernel.entry_line l join kernel.entry e on e.business_id = l.business_id and e.id = l.entry_id'
breaks 'goods that are there come in once more' $PK \
  '    if have <> 0 and never and not later then' \
  '    if false then'
breaks 'any quantity is taken for the shelf' $PK \
  '      if have <> q then' \
  '      if false then'
breaks 'a cost at one of two shelves' $PK \
  '     where not later and not pg_catalog.upper(a.code || '\''/'\'' || v.sku) = any (codes)' \
  '     where false'
breaks 'the cost of what is there adds units' $PK \
  '      update pg_temp.valuation_book k set on_hand = k.on_hand - q, crossed_units = k.crossed_units + q' \
  '      update pg_temp.valuation_book k set crossed_units = k.crossed_units + q'
breaks 'where opening stock lands is not asked' $N \
  '   where a.org_unit_id is not null' \
  '   where false'
breaks 'goods without a cost' $PK \
  '    if not later and (cost is null or cost <= 0) then' \
  '    if not later and cost is null then'
breaks 'a day to come' $PK \
  '  if effective > pg_catalog.clock_timestamp() then' \
  '  if false then'
breaks 'a line twice' $PK \
  '    if pg_catalog.upper(loc.code || '\''/'\'' || (line ->> '\''sku'\'')) = any (codes) then' \
  '    if false then'
breaks 'staff open stock' $L \
  '        command(info_open, GROUP_ADMIN, "select mod_stock.open($1)"),' \
  '        command(info_open, GROUP, "select mod_stock.open($1)"),'
breaks 'a cost comes onto goods without one' $K \
  '  if how = '\''receipt'\'' and k.on_hand > 0 and k.amount = 0 and k.last_receipt is null then' \
  '  if false then'
breaks 'goods sold at nothing come back among goods with a cost' $K \
  '  if how = '\''restock'\'' and amount = 0 and k.on_hand > 0 and k.last_receipt is not null' \
  '  if false and k.last_receipt is not null'
breaks 'the other side of nothing is a line of 0' $L0103 \
  '      elsif m = 0 and vval_id is null and worth_nothing then' \
  '      elsif false then'
breaks 'a line that values goods may not be 0' $L0103 \
  '      elsif m is null or (m = 0 and vval_id is null) then' \
  '      elsif m is null or m = 0 then'
breaks 'goods lost at nothing need a second line' $L0103 \
  '                            where t.values_variant_id is not null and t.amount_minor = 0) then' \
  '                            where false) then'
breaks 'the database refuses a line of 0' $K \
  '     and amount_minor is not null and (amount_minor <> 0 or values_variant_id is not null) and currency is not null)' \
  '     and amount_minor is not null and amount_minor <> 0 and currency is not null)'
breaks 'an opening is reversed and leaves the goods without a cost, in other words' $L0104 \
  '  done := kernel.reverse_event(kernel.may_be_reversed(' \
  '  done := kernel.reverse_event(('
breaks 'the opening does not say what is missing' $PK \
  '   where x.units > 0;' \
  '   where false;'
breaks 'a sale without a cost says nothing' $A \
  '    done.warnings = warnings;' \
  '    done.warnings = warnings; done.warnings.clear();'
breaks 'a sale without a cost opens no task' $U \
  '        .filter(|row| row["task"].is_null() && above_zero(&row["sold_at_no_cost"]))' \
  '        .filter(|_| false)'
breaks 'no list at night' $U \
  '    if night && seen["listed"] == false' \
  '    if false && seen["listed"] == false'
breaks 'the opening closes no task' $PS \
  '     where x.business_id = b and x.kind = '\''no-cost'\'' and x.status = '\''open'\''' \
  '     where false and x.business_id = b'

if run_tests | grep -qE '^(FAIL |NOBUILD|error: could not compile)'; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks: $caught caught, $missed missed or not run"
[ "$missed" -eq 0 ] && exit 1 || exit 2
