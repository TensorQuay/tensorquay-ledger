#!/usr/bin/env bash
# Refunds and exchanges (milestone M8, task 5c; design m8-shop-track.md, section 23), tested: each line below breaks, on
# purpose, a promise of giving goods and money back. A refund goes by lines of the sale or invoice it names (by number
# or by its command's key), each at its own written figures, never worked out again, part of a line rounded
# cumulatively; no more than is left, posted refunds only; restocked where the goods left from (or where asked) at the
# cost the line took, not as a receipt, or not at all; paid back as the payments say; linked refund_of, in the
# document's unit; a credit note settles what is owed first and credits the invoice when every line is back, and then
# the invoice is neither voided nor its payments reversed; an exchange is R- then S- in one event, its payment the
# signed difference, its sale linked exchange_of; refund.reverse undoes the whole event, moves a credited invoice back,
# and waits for the exchange's own refund; a line keeps its cost, backfilled with a check; staff's large refunds and
# back-dated sales wait for approval, `today` a fact of every rule, never a sale in the future; the world dates its
# sales, refunds and exchanges, writes their records long and changes the country pack's rate. Every break must make
# at least one of the tests named in run_tests fail. The files are restored after each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the files it changes:
#   verification/M8/T5c-refunds-mutations.sh
# or only the breaks whose description holds some words: ONLY="exchange" verification/M8/T5c-refunds-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
[ -f "$root/.dev/local.env" ] && . "$root/.dev/local.env"
K=migrations/0066_refunds.sql
# kernel.refund_of_named, reverse_refund and reverse_payment are replaced in 0070 (the reach fix)
K70=migrations/0070_reach.sql
M=crates/ledger-mod-sales/migrations/0004_refunds.sql
# mod_sales.lands is replaced in the module's 0005 (task 5d)
M5=crates/ledger-mod-sales/migrations/0005_payouts.sql
PACK=packs/domain/sales-1.5.toml
X=crates/ledger-control/src/expressions.rs
SIM=crates/ledger-sim/src/replay.rs
W=crates/ledger-sim/src/world/shop_small.rs
# task 9a restates these functions: their breaks are made where they are now
OK=migrations/0090_orders.sql
OM=crates/ledger-mod-sales/migrations/0009_orders.sql
# task 9b restates these functions: their breaks are made where they are now
PK=migrations/0091_platform_files.sql
PM=crates/ledger-mod-sales/migrations/0010_files.sql
# restated where what an undoing leaves is put right (M8)
L0104=migrations/0104_undone_goods.sql
# M8: what a closed shop sold; it restates functions of the files above, and their breaks point there
L0112=migrations/0112_closed_shops_sales.sql
# M8: what a closed shop sold; it restates functions of the files above, and their breaks point there
M14=crates/ledger-mod-sales/migrations/0014_closed_shops.sql
files="$L0104 $K $K70 $M $M5 $PACK $X $SIM $W $OK $OM $PK $PM $L0112 $M14"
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
     || ! scripts/capped cargo test -q -p ledgerd --test refunds --test sales_service --no-run >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p ledger-control --lib --no-run >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p ledger-sim --test shop_small --no-run >/dev/null 2>&1; then
    echo "NOBUILD"; return
  fi
  scripts/capped cargo test -p ledgerd --test refunds --no-fail-fast 2>&1 \
    | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
  scripts/capped cargo test -p ledgerd --test sales_service --no-fail-fast 2>&1 \
    | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
  scripts/capped cargo test -p ledger-control --lib expressions::tests --no-fail-fast 2>&1 \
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

breaks 'what is left not checked' $L0112 \
  '    if q > ol.quantity - r_units then' \
  '    if false then'
breaks 'part of a line'\''s total rounded on its own (not cumulatively)' $L0112 \
  '    line_total := pg_catalog.round(ol.total_minor * (r_units + q) / ol.quantity)::bigint - g.total;' \
  '    line_total := pg_catalog.round(ol.total_minor * q / ol.quantity)::bigint;'
breaks 'part of a line'\''s tax rounded on its own (the last unit'\''s remainder not taken)' $L0112 \
  '    line_tax := pg_catalog.round(coalesce(ol.tax_minor, 0) * (r_units + q) / ol.quantity)::bigint - g.tax;' \
  '    line_tax := pg_catalog.round(coalesce(ol.tax_minor, 0) * q / ol.quantity)::bigint;'
breaks 'part of a line'\''s tax divided before it multiplies (an exact half lost)' $L0112 \
  '    line_tax := pg_catalog.round(coalesce(ol.tax_minor, 0) * (r_units + q) / ol.quantity)::bigint - g.tax;' \
  '    line_tax := pg_catalog.round(coalesce(ol.tax_minor, 0) * ((r_units + q) / ol.quantity))::bigint - g.tax;'
breaks 'the refund'\''s tax worked out again at today'\''s rate' $L0112 \
  '    line_tax := pg_catalog.round(coalesce(ol.tax_minor, 0) * (r_units + q) / ol.quantity)::bigint - g.tax;' \
  '    line_tax := pg_catalog.round(line_total * kernel.tax_rate_on(ol.tax_code, today) / (100 + kernel.tax_rate_on(ol.tax_code, today)))::bigint;'
breaks 'what posted refunds gave back counts reversed ones' $L0112 \
  '     where k.business_id = b and k.to_document_id = orig.id and k.kind = '\''refund_of'\'' and d.status = '\''posted'\''' \
  '     where k.business_id = b and k.to_document_id = orig.id and k.kind = '\''refund_of'\'''
breaks 'what is left of a document counts reversed refunds' $K \
  '                                      and l.kind = '\''refund_of'\'' and r.status = '\''posted'\''), 0)::bigint' \
  '                                      and l.kind = '\''refund_of'\''), 0)::bigint'
breaks 'the restock at today'\''s average, not the line'\''s cost' $L0112 \
  '        '\''account'\'', inv.code, '\''currency'\'', inv.currency, '\''amount_minor'\'', costs[i],' \
  '        '\''account'\'', inv.code, '\''currency'\'', inv.currency, '\''amount_minor'\'', (select pg_catalog.round(k.amount::numeric / k.on_hand * qtys[i])::bigint from pg_temp.valuation_book k where k.sku = skus[i]),'
breaks 'the restock written as a receipt (its last cost moved)' $L0112 \
  '        '\''values'\'', pg_catalog.jsonb_build_object('\''sku'\'', skus[i], '\''quantity'\'', qtys[i]::text, '\''restock'\'', true)));' \
  '        '\''values'\'', pg_catalog.jsonb_build_object('\''sku'\'', skus[i], '\''quantity'\'', qtys[i]::text)));' \
  '  if restock and goods > 0 then' \
  '  if false then'
breaks 'restock ignored: the goods always go back' $L0112 \
  '  restock := (r ->> '\''restock'\'') = '\''true'\'';' \
  '  restock := true;'
breaks 'restocked at the business'\''s shop, not where the goods left' $L0112 \
  '      loc := kernel.refund_location(orig.id);' \
  '      loc := kernel.stock_location('\''LOC-BUGIS'\'');'
breaks 'the location given for a restock ignored' $L0112 \
  '      loc := kernel.stock_location(r ->> '\''location'\'');' \
  '      loc := kernel.refund_location(orig.id);'
breaks 'the restock'\''s cost of goods left in cost of goods' $L0112 \
  '      '\''account'\'', cost_code, '\''amount_minor'\'', -cost_sum, '\''currency'\'', inv.currency));' \
  '      '\''account'\'', cost_code, '\''amount_minor'\'', 0, '\''currency'\'', inv.currency));'
breaks 'the refund'\''s payments not checked' $L0112 \
  '  if paid <> paid_back then' \
  '  if false then'
breaks 'a refund line'\''s price not checked' $L0112 \
  '    if asked ->> '\''unit_price'\'' is not null' \
  '    if false'
breaks 'a refund line'\''s tax code not checked' $L0112 \
  '    if asked ->> '\''tax_code'\'' is not null and asked ->> '\''tax_code'\'' is distinct from ol.tax_code then' \
  '    if false then'
breaks 'a SKU on two lines taken without its line' $L0112 \
  '             and pg_catalog.upper(v.sku) = pg_catalog.upper(asked ->> '\''sku'\'')) > 1 then' \
  '             and pg_catalog.upper(v.sku) = pg_catalog.upper(asked ->> '\''sku'\'')) > 99 then'
breaks 'the refund_of link left out' $L0112 \
  '  perform kernel.link_documents(doc.id, orig.id, '\''refund_of'\'');' \
  '  perform 1;'
breaks 'a refund of a reversed sale taken' $L0112 \
  '  if (d.doc_type = '\''sale'\'' and d.status <> '\''posted'\'')' \
  '  if (false)'
breaks 'a refund of a refund taken as a sale'\''s' $L0112 \
  '  if d.doc_type = '\''refund'\'' then' \
  '  if false then'
breaks 'the refund in the root unit, not its document'\''s' $L0112 \
  '  lands := orig.org_unit_id;' \
  '  lands := kernel.root_unit(b);'
breaks 'a refund lands nowhere (its document'\''s unit not checked)' $M14 \
  '  if named is not null then' \
  '  if false then'
breaks 'a line without its cost refunded anyway' $L0112 \
  '    if ol.cost_minor is null and ol.variant_id is not null then' \
  '    if false then'
breaks 'a sale'\''s lines keep no cost' $OK \
  '      '\''cost_minor'\'', -((written -> '\''valued'\'' -> (i - 1) ->> '\''amount_minor'\'')::bigint)));' \
  '      '\''cost_minor'\'', null));'
breaks 'the backfill skips its check of variant and units' $K \
  '     and v.values_variant_id = g.variant_id and v.values_quantity = -g.quantity;' \
  '     and true;'
breaks 'a credit note pays back first, not what is owed' $L0112 \
  '    credited := least(total, owed);' \
  '    credited := 0;'
breaks 'what is owed ignores credit notes' $K \
  '                        and x.party_id is not null' \
  '                        and false'
breaks 'an invoice never credited' $K \
  '  select case when all_given_back then '\''credited'\''' \
  '  select case when false then '\''credited'\'''
breaks 'a refunded invoice voided' $L0112 \
  '  if refunded_by is not null then' \
  '  if false then'
breaks 'a payment of a refunded invoice reversed' $K70 \
  '  if refund is not null then' \
  '  if false then'
breaks 'a credited invoice not moved back when its refund is undone' $K70 \
  '    standing := kernel.invoice_standing(orig.id, false);' \
  '    standing := orig.status;'
breaks 'the exchange takes its S- number before its R-' $L0112 \
  '  -- 2. R-: the returns, restocked at their lines'\'' figures and cost, paid back by the payment'\''s way' \
  '  perform kernel.next_number('\''sale'\'');'
breaks 'the exchange'\''s difference not checked' $L0112 \
  '  if amount <> sold - returned then' \
  '  if false then'
breaks 'the exchange'\''s payment sign ignored' $L0112 \
  '  amount := kernel.sale_minor(pay ->> '\''amount'\'', '\''payment: amount'\'');' \
  '  amount := pg_catalog.abs(kernel.sale_minor(pay ->> '\''amount'\'', '\''payment: amount'\''));'
breaks 'the exchange_of link left out' $L0112 \
  '  perform kernel.link_documents((made ->> '\''document_id'\'')::uuid, orig.id, '\''exchange_of'\'');' \
  '  perform 1;'
breaks 'a fault in the exchange'\''s sale leaves its refund written' $L0112 \
  '  made := kernel.record_sale(pg_catalog.jsonb_strip_nulls(pg_catalog.jsonb_build_object(' \
  '  begin made := kernel.record_sale(pg_catalog.jsonb_strip_nulls(pg_catalog.jsonb_build_object(' \
  '                                                                           '\''amount'\'', kernel.sale_money(sold))))));' \
  '                                                                           '\''amount'\'', kernel.sale_money(sold)))))); exception when others then return pg_catalog.jsonb_build_object('\''document'\'', refunded ->> '\''document'\'', '\''refund'\'', refunded ->> '\''document'\''); end;'
breaks 'refund.reverse leaves the exchange'\''s sale posted' $K70 \
  '    perform kernel.move_document(docid::uuid, '\''reversed'\'', true);' \
  '    perform kernel.move_document(refund.id, '\''reversed'\'', true) where docid::uuid = refund.id;'
breaks 'refund.reverse over the exchange'\''s sale'\''s own refund' $K70 \
  '    if other is not null then' \
  '    if false then'
breaks 'a sale in the future taken' $M \
  '  if at > pg_catalog.clock_timestamp() then' \
  '  if false then'
breaks 'sale.record'\''s time not passed to the kernel' $PM \
  '    '\''outside_ref'\'', m ->> '\''outside_ref'\'', '\''effective_at'\'', mod_sales.not_future(m ->> '\''effective_at'\''),' \
  '    '\''outside_ref'\'', m ->> '\''outside_ref'\'','
breaks 'the refund limit holds nothing' $PACK \
  'condition = "given_back > 150.00" # a refund' \
  'condition = "given_back > 1500000.00" # a refund'
breaks 'the refund limit holds at 150.00' $PACK \
  'condition = "given_back > 150.00" # a refund' \
  'condition = "given_back >= 150.00" # a refund'
breaks 'a back-dated sale only warns' $PACK \
  'effect = "approval" # a back-dated sale' \
  'effect = "warn" # a back-dated sale'
breaks 'today'\''s sale held as back-dated' $PACK \
  'condition = "date < today" # a back-dated sale' \
  'condition = "date <= today" # a back-dated sale'
breaks 'today is the command'\''s date, not the business'\''s' $X \
  '    if let Ok(day) = Date::parse(plan.today) {' \
  '    if let Ok(day) = Date::parse(&plan.date()) {'
breaks 'the world'\''s sales, refunds and exchanges not dated' $SIM \
  '        || (DATED.contains(&command.name.as_str()) && !own_time)' \
  '        || false'
breaks 'the back-dated sale'\''s own time doubled by the world'\''s' $SIM \
  '        .any(|(name, _)| name == "effective_at");' \
  '        .any(|_| false);'
breaks 'a refund'\''s line not in its long form' $SIM \
  '    ("refund.record", "line", "line", SOLD),' \
  '    ("refund.record", "none", "line", SOLD),'
breaks 'an exchange'\''s return not in its long form' $SIM \
  '    ("exchange.record", "return", "return", &["sku", "quantity"]),' \
  '    ("exchange.record", "none", "return", &["sku", "quantity"]),'
breaks 'the world changes a rate table of its own' $W \
  'const GST_TABLE: &str = "gst";' \
  'const GST_TABLE: &str = "gst_rate";'

# Not here: the valuations of an exchange's returned and new variants locked in two calls, and a document's row locked
# after the valuations or the counter. The gate takes the business's write lock before every command that writes (M6,
# task 3), so no two refunds or exchanges overlap and no test can see either order (as tasks 5a and 5b found);
# lock_valuations refuses a variant that sorts before one already held in the event, which is all that is observable.
# Nor refund.reverse costing the restock again: it is kernel.reverse_entries, unchanged since task 5b and broken by its
# own script.

if run_tests | grep -qE '^(FAIL |NOBUILD|error: could not compile)'; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks: $caught caught, $missed missed or not run"
[ "$missed" -eq 0 ] && exit 1 || exit 2
