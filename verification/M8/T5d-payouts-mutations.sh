#!/usr/bin/env bash
# Payouts (milestone M8, task 5d; design m8-shop-track.md, section 24), tested: each line below breaks, on purpose, a
# promise of recording what a platform paid out. Each row's net is its amount less its fee and the payout's net the
# rows' together, else refused; a reference is taken once per source, refused before the counter; the fee's GST is
# worked out at the rate of paid_on by the fee's code on paid_on, rounded half away from zero, claimed only on a
# claimable code; the entry clears the clearing account by the gross, puts the net in the bank and the fee less what is
# claimed in fees, dated the start of paid_on, with no line of 0.00; the PO- carries the fee and its GST on its one
# line, in the root unit; the rows are kept and their orders looked up (by the source's outside reference, else by
# number), those not found listed; paid_on never in the future, the business's currency only; managers record
# payouts, landing in the root; event.reverse undoes one. Every break must make at least one of the tests named in
# run_tests fail. The files are restored after each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the files it changes:
#   verification/M8/T5d-payouts-mutations.sh
# or only the breaks whose description holds some words: ONLY="fee" verification/M8/T5d-payouts-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
[ -f "$root/.dev/local.env" ] && . "$root/.dev/local.env"
K=migrations/0067_payouts.sql
M=crates/ledger-mod-sales/migrations/0005_payouts.sql
PACK=packs/domain/sales-1.2.toml
# kernel.sale_lines and kernel.record_payout as they run now
L0098=migrations/0098_registered_for_tax.sql
OM=crates/ledger-mod-sales/migrations/0009_orders.sql
# task 9b restates these functions: their breaks are made where they are now
NP=crates/ledger-mod-sales/migrations/0016_before_the_first_day.sql
# M8: what a closed shop sold; it restates functions of the files above, and their breaks point there
M14=crates/ledger-mod-sales/migrations/0014_closed_shops.sql
files="$K $M $PACK $OM $NP $L0098 $M14"
for f in $files; do
  if ! git ls-files --error-unmatch -- "$f" >/dev/null 2>&1; then echo "$f is not known to git: stage it first" >&2; exit 64; fi
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
# a break that does not build proves nothing: it is counted as missed
# not `cargo test -q`: it prints no "test <name> ... FAILED" line (found in M5, task 1)
# the service's tests run the built tql: it is built first
run_tests() {
  if ! scripts/capped cargo build -q -p tql -p ledger-sim >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p ledgerd --test payouts --test sales_service --no-run >/dev/null 2>&1; then
    echo "NOBUILD"; return
  fi
  scripts/capped cargo test -p ledgerd --test payouts --no-fail-fast 2>&1 \
    | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
  scripts/capped cargo test -p ledgerd --test sales_service --no-fail-fast 2>&1 \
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

breaks 'the payout'\''s net check removed (SAL-012)' $L0098 \
  '  if net <> rows_net then' \
  '  if false then'
breaks 'the rows'\'' net check removed' $L0098 \
  '    if given_net is not null and given_net <> row_net then' \
  '    if false then'
breaks 'a row'\''s net kept as given (not worked out) when absent' $L0098 \
  '      '\''net_minor'\'', row_net));' \
  '      '\''net_minor'\'', given_net));'
breaks 'the fee'\''s GST at the rate of the day recorded, not paid_on'\''s' $L0098 \
  '    rate := kernel.tax_rate_on(code, paid_on);' \
  '    rate := kernel.tax_rate_on(code, today);'
breaks 'the fee'\''s GST rounded down' $L0098 \
  '    fee_tax := pg_catalog.round(fee_sum * rate / (100 + rate))::bigint;' \
  '    fee_tax := pg_catalog.floor(fee_sum * rate / (100 + rate))::bigint;'
breaks 'GST claimed on a blocked code' $L0098 \
  '    if tc.claimable and kernel.sale_setting' \
  '    if true and kernel.sale_setting'
breaks 'a sale code taken for the fee' $L0098 \
  '    if tc.applies_to not in ('\''purchase'\'', '\''both'\'') then' \
  '    if false then'
breaks 'the fee'\''s code read as of the day recorded' $L0098 \
  '  code := kernel.sale_setting('\''sales.fee_tax_code'\'', paid_on);' \
  '  code := kernel.sale_setting('\''sales.fee_tax_code'\'', today);'
breaks 'the answer does not name the day the fee'\''s code starts' $L0098 \
  ''\''fee_tax_code_from'\'', code_from::text,' \
  ''\''fee_tax_code_from'\'', null,'
breaks 'the answer does not name the fee'\''s code used' $L0098 \
  '|| pg_catalog.jsonb_build_object('\''fee_tax_code'\'', code);' \
  '|| pg_catalog.jsonb_build_object('\''fee_tax_code'\'', null);'
breaks 'the clearing account credited by the net' $L0098 \
  ''\''amount_minor'\'', -gross,' \
  ''\''amount_minor'\'', -net,'
breaks 'the input-tax line kept at 0.00 (not left out)' $L0098 \
  '  if claimed <> 0 then' \
  '  if code is not null then'
breaks 'the entry dated now, not the start of paid_on' $L0098 \
  '  effective := paid_on::timestamp at time zone zone;' \
  '  effective := pg_catalog.now();'
breaks 'the duplicate check removed' $L0098 \
  '   where d.business_id = b and d.source = doc_source and d.outside_ref = reference' \
  '   where d.business_id = b and false and d.source = doc_source and d.outside_ref = reference'
breaks 'the fee line'\''s GST not on the document line' $L0098 \
  ''\''tax_rate'\'', rate::text, '\''tax_minor'\'', fee_tax))));' \
  ''\''tax_rate'\'', rate::text, '\''tax_minor'\'', 0))));'
breaks 'the PO-'\''s total the gross, not the fee' $L0098 \
  '    '\''total_minor'\'', fee_sum, '\''tax_minor'\'', fee_tax,' \
  '    '\''total_minor'\'', gross, '\''tax_minor'\'', fee_tax,'
breaks 'the reference kept under payouts whatever the source' $L0098 \
  '  doc_source := case when source is null then '\''payouts'\'' else source || '\''-payouts'\'' end;' \
  '  doc_source := '\''payouts'\'';'
breaks 'the source'\''s length not checked' $L0098 \
  '  if source is not null and source !~ '\''^[a-z][a-z0-9_-]{0,22}$'\'' then' \
  '  if false then'
breaks 'another currency taken' $L0098 \
  '  if p ->> '\''currency'\'' is not null and p ->> '\''currency'\'' is distinct from clearing.currency then' \
  '  if false then'
breaks 'paid_on in the future taken' $NP \
  'and (m ->> '\''paid_on'\'')::date > today then' \
  'and false then'
breaks 'the rows not written' $NP \
  '    insert into mod_sales.payout_transaction (business_id, document_id, line_no, kind, order_ref, amount_minor,' \
  '    continue; insert into mod_sales.payout_transaction (business_id, document_id, line_no, kind, order_ref, amount_minor,'
breaks 'an order not found refused instead of listed' $NP \
  '      unmatched := unmatched || (t ->> '\''order'\'');' \
  '      perform kernel.refuse('\''payout.order-not-found'\'', '\''{}'\'', '\''the order is not found'\'');'
breaks 'orders not matched by number' $OM \
  '   where d.business_id = b and d.number = pg_catalog.upper(pg_catalog.btrim(word)) and d.doc_type in ('\''sale'\'', '\''invoice'\'');' \
  '   where false;'
breaks 'orders without a source matched by outside reference' $OM \
  '  if source is not null then' \
  '  select d.id into made from kernel.document d where d.business_id = b and d.outside_ref = word limit 1; if found then return made; end if; if source is not null then'
breaks 'the payout lands nowhere' $M14 \
  '  if command = '\''payout.record'\'' then' \
  '  if command = '\''payout.record'\'' then return '\''{}'\''; end if; if false then'
breaks 'staff granted payouts (and not managers)' $PACK \
  'role = "manager" # payouts' \
  'role = "staff" # payouts'
breaks 'a payout has no move to reversed' $PACK \
  'moves = [{ from = "posted", to = "reversed", by_kernel = true }] # a payout' \
  'moves = [] # a payout'

# Not here: the rows written in a transaction of their own (24.4): plpgsql has no autonomous transactions, and rows
# written before the kernel's part are rolled back by any refusal with the rest. Nor the duplicate check after the
# counter: the gate takes the business's write lock before every command that writes (M6, task 3), so no two payouts
# overlap and no test can see the order (as tasks 5a to 5c found).

if run_tests | grep -qE '^(FAIL |NOBUILD|error: could not compile)'; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks: $caught caught, $missed missed or not run"
[ "$missed" -eq 0 ] && exit 1 || exit 2
