#!/usr/bin/env bash
# A sale (milestone M8, task 5a; design m8-shop-track.md, section 21), tested: each line below breaks, on purpose, a
# promise of a sale. The kernel works out every figure: an order discount spread over the lines by value, half up, the
# remainder on the last, each share between zero and its line's value; tax included in the price, per line or per
# document by code as the setting says, at the rate of the sale's own day, refused while the setting is unset; the
# lines agree with the money entry; the payments equal the total, each method to its own account, an unknown method
# refused; the business's tax codes for sales only; a sale of nothing refused; the customer is the survivor of a
# merge; a location's back-order flag and the average cost hold; one event, the outside order taken once, landing in
# the location's unit, starting in the numbering's first status; staff's large discounts held by the sales pack's
# rule, which reads the command's inputs as facts; setting codes of three parts; the world's sales read in their long
# form, paid by method. Every break must make at least one of the tests named in run_tests fail. The files are
# restored after each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the files it changes:
#   verification/M8/T5a-sale-mutations.sh
# or only the breaks whose description holds some words: ONLY="spread" verification/M8/T5a-sale-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
[ -f "$root/.dev/local.env" ] && . "$root/.dev/local.env"
K=migrations/0064_sales.sql
K83=migrations/0083_events_in_reach.sql
# task 5b: record_sale's arithmetic is kernel.sale_lines, and record_sale and sale_lines_agree are replaced, in 0065
K5=migrations/0065_invoices.sql
# task 5c: record_sale is replaced in 0066 (its lines keep their cost); mod_sales.record in the module's 0004
K6=migrations/0066_refunds.sql
M4=crates/ledger-mod-sales/migrations/0004_refunds.sql
V=migrations/0059_valuation.sql
# kernel.write_entry is replaced in 0076 (M8, stock without a cost)
L0076=migrations/0076_stock_open.sql
M=crates/ledger-mod-sales/migrations/0002_sales.sql
PACK=packs/domain/sales-1.5.toml
X=crates/ledger-control/src/expressions.rs
SIM=crates/ledger-sim/src/replay.rs
W=crates/ledger-sim/src/world/shop_small.rs
# task 9a restates these functions: their breaks are made where they are now
OK=migrations/0090_orders.sql
# and the registration for tax restates sale_lines and record_payout
L0098=migrations/0098_registered_for_tax.sql
OM=crates/ledger-mod-sales/migrations/0009_orders.sql
PM=crates/ledger-mod-sales/migrations/0010_files.sql
# restated where a cost got its own day (M8)
L0103=migrations/0103_cost_on_its_day.sql
files="$L0103 $K $K83 $K5 $K6 $V $L0076 $M $M4 $PACK $X $SIM $W $OK $OM $PM $L0098"
for f in $files; do
  if ! git ls-files --error-unmatch -- "$f" >/dev/null 2>&1; then echo "$f is not known to git: stage it first" >&2; exit 64; fi
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
# a break that does not build proves nothing: it is counted as missed
# not `cargo test -q`: it prints no "test <name> ... FAILED" line (found in M5, task 1)
# the service's tests run the built tql and ledger-sim: they are built first
run_tests() {
  if ! scripts/capped cargo build -q -p tql -p ledger-sim >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p ledgerd --test sales --test sales_service --no-run >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p ledger-control --lib --no-run >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p ledger-sim --test shop_small --no-run >/dev/null 2>&1; then
    echo "NOBUILD"; return
  fi
  scripts/capped cargo test -p ledgerd --test sales --no-fail-fast 2>&1 \
    | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
  scripts/capped cargo test -p ledgerd --test sales_service --no-fail-fast 2>&1 \
    | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
  scripts/capped cargo test -p ledger-control --lib --no-fail-fast expressions::tests 2>&1 \
    | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
  scripts/capped cargo test -p ledger-sim --test shop_small --no-fail-fast 2>&1 \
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

breaks 'the order discount all on the first line' $L0098 \
  '  shares := kernel.sale_spread(order_discount, nets[1:goods]);' \
  '  shares := pg_catalog.array_fill(0::bigint, array[goods]); shares[1] := order_discount;'
breaks 'the spread'\''s remainder on the first line, not the last' $K \
  '  for i in 1 .. k - 1 loop' \
  '  for i in 2 .. k loop' \
  '  shares[k] := amount - given;' \
  '  shares[1] := amount - given;'
breaks 'the spread by count, not by value' $K \
  'pg_catalog.round(amount * weights[i] / whole)::bigint' \
  'pg_catalog.round(amount::numeric / k)::bigint'
breaks 'the spread rounded down, not half up' $K \
  'pg_catalog.round(amount * weights[i] / whole)::bigint' \
  'pg_catalog.trunc(amount * weights[i] / whole)::bigint'
breaks 'the last line'\''s share left below zero' $K \
  '  if shares[k] < 0 then' \
  '  if false then'
breaks 'the last line'\''s share left above its value' $K \
  '  elsif shares[k] > weights[k] then' \
  '  elsif false then'
breaks 'tax worked out exclusive (price x rate / 100)' $L0098 \
  'taxes[i] := pg_catalog.round(totals[i] * rates[i] / (100 + rates[i]))::bigint;' \
  'taxes[i] := pg_catalog.round(totals[i] * rates[i] / 100)::bigint;'
breaks 'tax per line where the setting says per document' $L0098 \
  '    if rounding = '\''document'\'' then' \
  '    if false then'
breaks 'tax per document where the setting says per line' $L0098 \
  '    if rounding = '\''document'\'' then' \
  '    if true then'
breaks 'the document'\''s tax not spread back to its lines' $L0098 \
  '            taxes[group_idx[j]] := spread[j];' \
  '            taxes[group_idx[j]] := pg_catalog.round(group_totals[j] * rates[group_idx[j]] / (100 + rates[group_idx[j]]))::bigint;'
breaks 'the rate read on the day recorded, not the sale'\''s own day' $L0098 \
  'kernel.tax_rate_on(t.code, day)' \
  'kernel.tax_rate_on(t.code, today)'
breaks 'tax.rounding unset taken as per line' $L0098 \
  '    if rounding is null then' \
  '    if false then'
breaks 'the agreement check'\''s body emptied' $K5 \
  '  if totals <> payments_minor or taxes <> tax_line_minor then' \
  '  if false then'
breaks 'the payments'\'' total not checked' $OK \
  '  if paid <> total then' \
  '  if false then'
breaks 'every payment on the first method'\''s account' $OK \
  '    pay_acc := kernel.sale_account('\''sales.method.'\'' || method, today);' \
  '    pay_acc := kernel.sale_account('\''sales.method.'\'' || (s -> '\''payments'\'' -> 0 ->> '\''method'\''), today);'
breaks 'an unknown method falls back to cash' $OK \
  '    if method is null or not exists (select 1 from control.setting_def d' \
  '    if method is null and not exists (select 1 from control.setting_def d' \
  '    pay_acc := kernel.sale_account('\''sales.method.'\'' || method, today);' \
  '    pay_acc := kernel.sale_account(coalesce((select d.code from control.setting_def d where d.business_id = b and d.code = '\''sales.method.'\'' || method), '\''sales.method.cash'\''), today);'
breaks 'the tax code not checked against the business'\''s (an unknown one taken as exempt)' $L0098 \
  '    select * into t from kernel.tax_code x where x.business_id = b and x.code = code;' \
  '    select * into t from kernel.tax_code x where x.business_id = b and x.code = coalesce((select y.code from kernel.tax_code y where y.business_id = b and y.code = code), '\''ES'\'');'
breaks 'a purchase code taken on a sale' $L0098 \
  '    if t.applies_to = '\''purchase'\'' then' \
  '    if false then'
breaks 'a sale of 0.00 taken' $OK \
  '  if total = 0 then' \
  '  if false then'
breaks 'a quantity of zero or below taken' $L0098 \
  '    if coalesce(q, 0) <= 0 then' \
  '    if q is null then'
breaks 'the document'\''s party the duplicate, not the survivor' $OK \
  '    select coalesce(p.merged_into_id, p.id) into party from kernel.party p' \
  '    select p.id into party from kernel.party p'
breaks 'first_status ignored (posted always)' $OK \
  '    '\''doc_type'\'', '\''sale'\'', '\''status'\'', coalesce(status, '\''posted'\''),' \
  '    '\''doc_type'\'', '\''sale'\'', '\''status'\'', '\''posted'\'','
breaks 'the sale'\''s document in the root unit, not the location'\''s' $OK \
  ''\''unit'\'', loc.org_unit_id, '\''party'\'', s ->> '\''party'\'','  \
  ''\''party'\'', s ->> '\''party'\'','
breaks 'the money entry'\''s failure swallowed (two writes, not one event)' $OK \
  '  written := kernel.write_entry(pg_catalog.jsonb_build_object('\''kind'\'', '\''money'\'', '\''lines'\'', mlines, '\''document_id'\'', doc.id,' \
  '  begin written := kernel.write_entry(pg_catalog.jsonb_build_object('\''kind'\'', '\''money'\'', '\''lines'\'', mlines, '\''document_id'\'', doc.id,' \
  '  perform kernel.sale_lines_agree(costed, pay_written, tax_written);' \
  '  exception when others then written := '\''{}'\''::jsonb; end; perform kernel.sale_lines_agree(costed, pay_written, tax_written);'
breaks 'setting codes back to two parts' $K \
  '(\.[a-z][a-z0-9_]{0,40}){0,2}$'\'');' \
  '(\.[a-z][a-z0-9_]{0,40})?$'\'');'
breaks 'the location'\''s back-order flag ignored' $L0103 \
  '    if not bal.allow_negative and short then' \
  '    if false and short then'
breaks 'goods sold at the last receipt'\''s cost, not the average' $V \
  'average := pg_catalog.round(k.amount::numeric / k.on_hand)::bigint;' \
  'average := coalesce(k.last_receipt, 0);'
breaks 'the outside order'\''s reference left out' $PM \
  ''\''party'\'', m ->> '\''party'\'', '\''source'\'', m ->> '\''source'\'',' \
  ''\''party'\'', m ->> '\''party'\'',' \
  '    '\''outside_ref'\'', m ->> '\''outside_ref'\'', '\''effective_at'\'', mod_sales.not_future(' \
  '    '\''outside_ref'\'', null, '\''effective_at'\'', mod_sales.not_future('
breaks 'the sale lands nowhere (the actor'\''s reach not checked)' $M \
  'pg_catalog.upper(m ->> '\''location'\'')' \
  'pg_catalog.upper(m ->> '\''nothing'\'')'
breaks 'kernel.record_sale granted to the service' $M \
  'grant execute on function mod_sales.record(jsonb), mod_sales.landing(jsonb) to ledger_app;' \
  'grant execute on function mod_sales.record(jsonb), mod_sales.landing(jsonb), kernel.record_sale(jsonb) to ledger_app;'
breaks 'the discount rule'\''s bound 20 % -> 25 %' $PACK \
  'condition = "lines.any(l, l.discount * 100 > l.quantity * l.unit_price * 20 || (l.discount * lines.sum(k, k.quantity * k.unit_price - k.discount) + order_discount * (l.quantity * l.unit_price - l.discount)) * 100 > l.quantity * l.unit_price * lines.sum(k, k.quantity * k.unit_price - k.discount) * 20)" # a sale' \
  'condition = "lines.any(l, l.discount * 100 > l.quantity * l.unit_price * 25 || (l.discount * lines.sum(k, k.quantity * k.unit_price - k.discount) + order_discount * (l.quantity * l.unit_price - l.discount)) * 100 > l.quantity * l.unit_price * lines.sum(k, k.quantity * k.unit_price - k.discount) * 25)" # a sale'
breaks 'the discount rule holds at the limit (>= for >)' $PACK \
  'condition = "lines.any(l, l.discount * 100 > l.quantity * l.unit_price * 20 || (l.discount * lines.sum(k, k.quantity * k.unit_price - k.discount) + order_discount * (l.quantity * l.unit_price - l.discount)) * 100 > l.quantity * l.unit_price * lines.sum(k, k.quantity * k.unit_price - k.discount) * 20)" # a sale' \
  'condition = "lines.any(l, l.discount * 100 >= l.quantity * l.unit_price * 20 || (l.discount * lines.sum(k, k.quantity * k.unit_price - k.discount) + order_discount * (l.quantity * l.unit_price - l.discount)) * 100 > l.quantity * l.unit_price * lines.sum(k, k.quantity * k.unit_price - k.discount) * 20)" # a sale'
breaks 'the discount rule reads the line discount only' $PACK \
  'condition = "lines.any(l, l.discount * 100 > l.quantity * l.unit_price * 20 || (l.discount * lines.sum(k, k.quantity * k.unit_price - k.discount) + order_discount * (l.quantity * l.unit_price - l.discount)) * 100 > l.quantity * l.unit_price * lines.sum(k, k.quantity * k.unit_price - k.discount) * 20)" # a sale' \
  'condition = "lines.any(l, l.discount * 100 > l.quantity * l.unit_price * 20)" # a sale'
breaks 'the discount rule holds nothing' $PACK \
  'condition = "lines.any(l, l.discount * 100 > l.quantity * l.unit_price * 20 || (l.discount * lines.sum(k, k.quantity * k.unit_price - k.discount) + order_discount * (l.quantity * l.unit_price - l.discount)) * 100 > l.quantity * l.unit_price * lines.sum(k, k.quantity * k.unit_price - k.discount) * 20)" # a sale' \
  'condition = "lines.any(l, l.quantity < 0)" # a sale'
breaks 'a module command'\''s inputs are no facts of its rules' $X \
  '            facts.entry(spec.name.clone()).or_insert(ty);' \
  '            let _ = ty;'
breaks 'an input named as a core fact takes its place' $X \
  '        if facts.contains_key(&spec.name) {' \
  '        if false {'
breaks 'the world'\''s sale payment given as --pay' $SIM \
  '("sale.record", "pay", "payment", &["method", "amount"]),' \
  '("sale.record", "pay", "pay", &["method", "amount"]),'
breaks 'the world'\''s sale line not in its long form' $SIM \
  '        &["sku", "quantity", "unit_price", "tax_code"],' \
  '        &["sku", "quantity", "unit_price", "tax_code", "none"],'
breaks 'the world pays by account, not by method' $W \
  '        "CASH" => "cash",' \
  '        "CASH" => "CASH",'

if run_tests | grep -qE '^(FAIL |NOBUILD|error: could not compile)'; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks: $caught caught, $missed missed or not run"
[ "$missed" -eq 0 ] && exit 1 || exit 2
