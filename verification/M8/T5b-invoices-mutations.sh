#!/usr/bin/env bash
# Invoices, payments and quotes (milestone M8, task 5b; design m8-shop-track.md, section 22), tested: each line below
# breaks, on purpose, a promise of selling on credit. What an invoice owes is read under its row's lock, before the
# payment's counter, and more than that is refused; the invoice moves to part paid or paid, and back when a payment is
# undone; a payment pays its invoice by a link, and a reversed one counts no more; a void is the invoice's entries
# reversed exactly, refused while anything is paid; event.reverse refuses a linked document and a type with no move to
# reversed; prices before tax take the tax on the line's value, per line or per document as the setting says, spread
# back, the total with its tax; an invoice is to a party that was not erased; its due day is given or from the terms,
# never before its day; a quote holds its prices and inclusive or not, takes the day's tax on acceptance, is accepted
# once, linked, and not after its last day; staff's large discounts are held on invoices and quotes too; a payment
# lands in its invoice's unit; a document's template shows its customer, the customer's UEN and the business's GST
# number. Every break must make at least one of the tests named in run_tests fail. The files are restored after each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the files it changes:
#   verification/M8/T5b-invoices-mutations.sh
# or only the breaks whose description holds some words: ONLY="quote" verification/M8/T5b-invoices-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
[ -f "$root/.dev/local.env" ] && . "$root/.dev/local.env"
K=migrations/0065_invoices.sql
# task 5c: invoice_owed, reverse_payment, void_invoice and record_invoice are replaced in 0066; mod_sales.lands in the
# module's 0004, and again in its 0005 (task 5d)
K6=migrations/0066_refunds.sql
# and the reach fix (0070) replaces kernel.reverse_payment again
K70=migrations/0070_reach.sql
# after 8b-4: replaced again in 0071, the journal's commands in reach
L0071=migrations/0071_reach_journal.sql
# replaced again in 0083, a linked document named only in reach
L0083=migrations/0083_events_in_reach.sql
M4=crates/ledger-mod-sales/migrations/0004_refunds.sql
M5=crates/ledger-mod-sales/migrations/0005_payouts.sql
M=crates/ledger-mod-sales/migrations/0003_invoices.sql
PACK=packs/domain/sales-1.5.toml
G=crates/ledger-gate/src/lib.rs
# kernel.sale_lines and kernel.record_payout as they run now
L0098=migrations/0098_registered_for_tax.sql
# M8: what a closed shop sold; it restates functions of the files above, and their breaks point there
L0112=migrations/0112_closed_shops_sales.sql
M14=crates/ledger-mod-sales/migrations/0014_closed_shops.sql
files="$K $K6 $K70 $M $M4 $M5 $PACK $G migrations/0071_reach_journal.sql migrations/0083_events_in_reach.sql $L0098 $L0112 $M14"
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
     || ! scripts/capped cargo test -q -p ledgerd --test invoices --test sales_service --no-run >/dev/null 2>&1; then
    echo "NOBUILD"; return
  fi
  scripts/capped cargo test -p ledgerd --test invoices --no-fail-fast 2>&1 \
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

breaks 'the over-payment check removed' $L0112 \
  '  if amount > owed then' \
  '  if false then'
# Not here: what is owed read without the invoice's row lock. The gate takes the business's write lock before every
# command that writes (M6, task 3), so two payments never overlap: the row lock is the kernel's own guard, no test sees
# it (the first series missed it).
breaks 'a payment of a paid invoice taken' $L0112 \
  '  if invoice.status not in ('\''issued'\'', '\''part_paid'\'') then' \
  '  if false then'
breaks 'the invoice not moved when paid' $L0112 \
  '  if moved_to <> invoice.status then' \
  '  if false then'
breaks 'paid when anything is paid (part paid skipped)' $L0112 \
  '  moved_to := case when left_owed = 0 then '\''paid'\'' else '\''part_paid'\'' end;' \
  '  moved_to := '\''paid'\'';'
breaks 'what is owed counts reversed payments' $K6 \
  'and l.kind = '\''payment_for'\'' and p.status = '\''posted'\''), 0)::bigint' \
  'and l.kind = '\''payment_for'\''), 0)::bigint'
breaks 'the payment_for link not written' $L0112 \
  '  perform kernel.link_documents(doc.id, invoice.id, '\''payment_for'\'');' \
  '  perform 1;'
breaks 'the invoice not moved back when a payment is reversed' $K70 \
  '  if invoice.status <> moved_to then' \
  '  if false then'
breaks 'a void allowed with a payment' $L0112 \
  '  if paid > 0 then' \
  '  if false then'
breaks 'a void that works the tax out again with today'\''s rounding' $L0112 \
  '  perform kernel.move_document(invoice.id, '\''voided'\'', true);' \
  '  perform kernel.write_entry(pg_catalog.jsonb_build_object('\''kind'\'', '\''money'\'', '\''document_id'\'', invoice.id, '\''lines'\'', pg_catalog.jsonb_build_array(pg_catalog.jsonb_build_object('\''account'\'', '\''GST-OUTPUT'\'', '\''currency'\'', invoice.currency, '\''amount_minor'\'', invoice.tax_minor - (kernel.sale_lines('\''invoice'\'', (select pg_catalog.jsonb_agg(pg_catalog.jsonb_build_object('\''sku'\'', v.sku, '\''quantity'\'', l.quantity::text, '\''unit_price'\'', kernel.sale_money(l.unit_price_minor), '\''tax_code'\'', l.tax_code) order by l.line_no) from kernel.document_line l join kernel.item_variant v on v.business_id = l.business_id and v.id = l.variant_id where l.business_id = invoice.business_id and l.document_id = invoice.id), null, (select x.prices_include_tax::text from mod_sales.invoice x where x.document_id = invoice.id)::boolean, kernel.sale_setting('\''tax.rounding'\'', pg_catalog.now()::date), pg_catalog.now()::date) ->> '\''tax_minor'\'')::bigint), pg_catalog.jsonb_build_object('\''account'\'', '\''SALES'\'', '\''currency'\'', invoice.currency, '\''amount_minor'\'', (kernel.sale_lines('\''invoice'\'', (select pg_catalog.jsonb_agg(pg_catalog.jsonb_build_object('\''sku'\'', v.sku, '\''quantity'\'', l.quantity::text, '\''unit_price'\'', kernel.sale_money(l.unit_price_minor), '\''tax_code'\'', l.tax_code) order by l.line_no) from kernel.document_line l join kernel.item_variant v on v.business_id = l.business_id and v.id = l.variant_id where l.business_id = invoice.business_id and l.document_id = invoice.id), null, (select x.prices_include_tax::text from mod_sales.invoice x where x.document_id = invoice.id)::boolean, kernel.sale_setting('\''tax.rounding'\'', pg_catalog.now()::date), pg_catalog.now()::date) ->> '\''tax_minor'\'')::bigint - invoice.tax_minor))), null); perform kernel.move_document(invoice.id, '\''voided'\'', true);'
breaks 'event.reverse'\''s link check removed' $L0083 \
  '    if found then' \
  '    if false then'
breaks 'event.reverse'\''s check of a type with no move to reversed removed' $L0083 \
  '    if not exists (select 1 from kernel.workflow_move m' \
  '    if false and not exists (select 1 from kernel.workflow_move m'
breaks 'prices before tax worked out as inclusive (per line)' $L0098 \
  '            taxes[i] := pg_catalog.round(totals[i] * rates[i] / 100)::bigint;' \
  '            taxes[i] := pg_catalog.round(totals[i] * rates[i] / (100 + rates[i]))::bigint;'
breaks 'prices before tax worked out as inclusive (per document)' $L0098 \
  '            group_tax := pg_catalog.round(group_tax * rates[group_idx[1]] / 100)::bigint;' \
  '            group_tax := pg_catalog.round(group_tax * rates[group_idx[1]] / (100 + rates[group_idx[1]]))::bigint;'
breaks 'a line'\''s total before tax kept without its tax' $L0098 \
  '      totals[i] := totals[i] + taxes[i];' \
  '      totals[i] := totals[i];'
breaks 'the per-document tax before tax not spread back' $L0098 \
  '            taxes[group_idx[j]] := spread[j];' \
  '            taxes[group_idx[j]] := pg_catalog.round(group_totals[j] * rates[group_idx[j]] / 100)::bigint;'
breaks 'prices_include_tax ignored (always inclusive)' $K \
  '  return given = '\''true'\'';' \
  '  return true;'
breaks 'a redacted party taken for a new invoice' $K6 \
  '  if named.named_redacted is not null or named.survivor_redacted is not null then' \
  '  if false then'
breaks 'what is owed written without the party' $K6 \
  '    '\''account'\'', receivable.code, '\''amount_minor'\'', total, '\''currency'\'', receivable.currency, '\''party'\'', owner_code));' \
  '    '\''account'\'', receivable.code, '\''amount_minor'\'', total, '\''currency'\'', receivable.currency));'
breaks 'a due day before the invoice'\''s day taken' $M \
  '    if due < today then' \
  '    if false then'
breaks 'the terms ignored' $M \
  '  terms := kernel.sale_setting('\''sales.invoice_terms_days'\'', today);' \
  '  terms := null;'
breaks 'a quote'\''s last day in the past taken' $M \
  '  if last_day < today then' \
  '  if false then'
breaks 'an expired quote accepted' $M \
  '  if terms.valid_until < mod_sales.today() then' \
  '  if false then'
breaks 'a quote not moved when accepted (accepted twice)' $M \
  '  perform kernel.move_document(q.id, '\''accepted'\'', true);' \
  '  perform 1;'
breaks 'the from_quote link left out' $M \
  '  perform kernel.link_documents((done ->> '\''document_id'\'')::uuid, q.id, '\''from_quote'\'');' \
  '  perform 1;'
breaks 'the quote'\''s prices taken as including tax on acceptance' $M \
  '      '\''prices_include_tax'\'', terms.prices_include_tax::text, '\''payments'\'', m -> '\''payments'\'',' \
  '      '\''prices_include_tax'\'', '\''true'\'', '\''payments'\'', m -> '\''payments'\'','
breaks 'the quote'\''s tax taken from its own day' $M \
  '      '\''prices_include_tax'\'', terms.prices_include_tax::text, '\''payments'\'', m -> '\''payments'\'',' \
  '      '\''prices_include_tax'\'', terms.prices_include_tax::text, '\''payments'\'', m -> '\''payments'\'', '\''effective_at'\'', q.effective_at,'
breaks 'a payment lands nowhere (its invoice'\''s unit not checked)' $M14 \
  '  if named is not null then' \
  '  if false then'
breaks 'the discount rule holds nothing on an invoice' $PACK \
  'condition = "lines.any(l, l.discount * 100 > l.quantity * l.unit_price * 20 || (l.discount * lines.sum(k, k.quantity * k.unit_price - k.discount) + order_discount * (l.quantity * l.unit_price - l.discount)) * 100 > l.quantity * l.unit_price * lines.sum(k, k.quantity * k.unit_price - k.discount) * 20)" # an invoice' \
  'condition = "lines.any(l, l.quantity < 0)" # an invoice'
breaks 'the discount rule holds nothing on a quote' $PACK \
  'condition = "lines.any(l, l.discount * 100 > l.quantity * l.unit_price * 20 || (l.discount * lines.sum(k, k.quantity * k.unit_price - k.discount) + order_discount * (l.quantity * l.unit_price - l.discount)) * 100 > l.quantity * l.unit_price * lines.sum(k, k.quantity * k.unit_price - k.discount) * 20)" # a quote' \
  'condition = "lines.any(l, l.quantity < 0)" # a quote'
breaks 'the template'\''s customer left out' $G \
  '                    '\''customer'\'', pv.name, '\''customer_code'\'', cp.code, \' \
  '                    '\''customer'\'', null::text, '\''customer_code'\'', cp.code, \'
breaks 'the template'\''s customer UEN from no field' $G \
  'f.name = '\''uen'\''' \
  'f.name = '\''none'\'''
breaks 'the template'\''s GST number from no setting' $G \
  'control.setting_on('\''tax.registration_no'\'', \' \
  'control.setting_on('\''tax.registration_none'\'', \'

if run_tests | grep -qE '^(FAIL |NOBUILD|error: could not compile)'; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks: $caught caught, $missed missed or not run"
[ "$missed" -eq 0 ] && exit 1 || exit 2
