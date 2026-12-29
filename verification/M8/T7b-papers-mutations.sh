#!/usr/bin/env bash
# The papers a shop gives its customer (milestone M8, task 7b, first part), tested: each line below breaks, on purpose, a
# promise of them. Every shop has an invoice, a receipt and a refund; each says who sells, what was sold in the words of
# its day, in which money, what was taken off, when it is due and what a refund gives back; a country's own come first; one that no longer stands says so; and
# the page reads as an invoice. Every break must make at least one of the tests named in run_tests fail. The files are
# restored after each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the files it changes:
#   verification/M8/T7b-papers-mutations.sh
# or only the breaks whose description matches a pattern:
#   ONLY="due" verification/M8/T7b-papers-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
[ -f "$root/.dev/local.env" ] && . "$root/.dev/local.env"
T=crates/ledger-control/src/templates.rs
G=crates/ledger-gate/src/lib.rs
D=crates/ledger-gate/src/module.rs
L=crates/ledger-services/src/exports/printed.rs
M=crates/ledger-mod-sales/migrations/0007_printed.sql
S=packs/domain/sales-1.5.toml
files="$T $G $D $L $M $S"
for f in $files; do
  if ! git ls-files --error-unmatch -- "$f" >/dev/null 2>&1; then echo "$f is not known to git: stage it first" >&2; exit 64; fi
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
# a break that does not build proves nothing: it is counted as missed (the packs and the module's migrations are built in)
# not `cargo test -q`: it prints no "test <name> ... FAILED" line (found in M5, task 1)
run_tests() {
  if ! scripts/capped cargo build -q -p ledgerd -p tql >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p ledger-control --lib --no-run >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p ledger-services --lib --no-run >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p ledger-gate --test modules --no-run >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p ledgerd --test papers --no-run >/dev/null 2>&1; then
    echo "NOBUILD"; return
  fi
  { scripts/capped cargo test -p ledger-control --lib templates --no-fail-fast 2>&1
    scripts/capped cargo test -p ledger-services --lib printed --no-fail-fast 2>&1
    scripts/capped cargo test -p ledger-gate --test modules --no-fail-fast 2>&1
    scripts/capped cargo test -p ledgerd --test papers --no-fail-fast 2>&1; } \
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
  # ONLY=<pattern>: run only the breaks whose description matches it (grep -E)
  if [ -n "${ONLY-}" ] && ! printf '%s\n' "$what" | grep -qE -- "$ONLY"; then return; fi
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

breaks 'a line has no words' $G \
  '                                '\''description'\'', coalesce(l.description, \' \
  '                                '\''description'\'', coalesce(null, l.description) , '\''unused'\'', coalesce(l.description, \'
breaks 'today'\''s name of an item for that day'\''s' $G \
  '                                    order by (i.valid_from <= d.effective_at) desc, \' \
  '                                    order by i.version desc, \'
breaks 'a day before the item was written down has its last name' $G \
  '                                             case when i.valid_from <= d.effective_at then i.version end desc, \' \
  '                                             i.version desc, \'
breaks 'a field not everybody may read is printed' $G \
  '                                              group by f.name having bool_and(f.field_class = '\''public'\'')) f \' \
  '                                              group by f.name) f \'
breaks 'what was off the whole order is not said' $G \
  '                                '\''order_discount_minor'\'', l.order_discount_minor, '\''total_minor'\'', l.total_minor) \' \
  '                                '\''order_discount_minor'\'', 0, '\''total_minor'\'', l.total_minor) \'
breaks 'the order'\''s discount is left in a line'\''s total' $T \
  '            shown += off_order(line);' \
  '            shown += 0 * off_order(line);'
breaks 'the tax is left in a line of prices before tax' $T \
  '            shown -= line["tax_minor"].as_i64().unwrap_or(0);' \
  '            shown -= 0;'
breaks 'a line'\''s own discount is not said' $T \
  '        if !self.said_at_line {' \
  '        if self.said_at_line {'
breaks 'the page does not say a line'\''s own discount' $L \
  '                note.iter()' \
  '                note.iter().take(0)'
breaks 'a refund'\''s share of the discount stands under its lines' $T \
  '            discount_below: !document["credit_of"].is_string(),' \
  '            discount_below: true,'
breaks 'the receipt does not say how it was paid' $S \
  'totals = ["discount", "total", "tax_included", "sales.paid"]' \
  'totals = ["discount", "total", "tax_included"]'
breaks 'the tax in the prices stands above the total' $S \
  'totals = ["discount", "total", "tax_included", "sales.paid"]' \
  'totals = ["discount", "tax_included", "total", "sales.paid"]'
breaks 'an exchange'\''s sale says only the money' $M \
  " and e.command = 'sale.record'" \
  ""
breaks 'the seller'\''s name left out' $G \
  ''\''tax_minor'\'', d.tax_minor, '\''business_name'\'', b.name, \' \
  ''\''tax_minor'\'', d.tax_minor, '\''business_name'\'', null, \'
breaks 'a void has no day' $G \
  '                    '\''status'\'', d.status, '\''status_day'\'', (select' \
  '                    '\''status'\'', d.status, '\''status_date'\'', (select'
breaks 'a module may print under another'\''s name' $D \
  '                    .is_some_and(|rest| rest.starts_with('\''.'\'') && rest.len() > 1)' \
  '                    .is_none_or(|rest| rest.starts_with('\''.'\'') || !rest.is_empty())'
breaks 'a void'\''s mark left out' $T \
  '        "voided" => "VOID",' \
  '        "voided" => return None,'
breaks 'a paid invoice is marked' $T \
  '        _ => return None,' \
  '        _ => "PAID",'
breaks 'no tax charged is said to be some' $T \
  '            "tax_included" if tax != 0 && !adding.tax_below => say(name, words, tax),' \
  '            "tax_included" => say(name, words, tax),'
breaks 'a module'\''s field without its label' $T \
  '            (given["label"].as_str().unwrap_or_default(), &given["value"])' \
  '            ("", &given["value"])'
breaks 'the day due of another invoice' $M \
  '       where d.business_id = foundation.current_business() and d.number = $1),' \
  '       where d.business_id = foundation.current_business() order by d.number limit 1),'
breaks 'the plain template before the country'\''s' $S \
  'order = 900 # an invoice' \
  'order = 0 # an invoice'
breaks 'a sale has no paper' $S \
  'doc_types = ["sale"]' \
  'doc_types = ["quote"]'
breaks 'the plain invoice calls itself a tax invoice' $S \
  'title = "Invoice"' \
  'title = "Tax invoice"'
breaks 'the amounts end where they like' $L \
  '            sheet.put_right(x + width, width, y, size, text)?;' \
  '            sheet.put(x, y, size, text.clone());'
breaks 'the totals stand alone' $L \
  '                needed += ending;' \
  '                needed += 0.0 * ending;'
breaks 'the closing words stand alone' $L \
  '    if !closing.is_empty() && closing.len() <= MOST_LINES {' \
  '    if false {'
breaks 'a page without its heads' $L \
  '                heads(&mut sheet, drawn, &columns)?;' \
  '                let _ = &columns;'
breaks 'a wide column runs into the next' $L \
  '        widths.iter_mut().for_each(|width| *width *= scale);' \
  '        let _ = scale;'
breaks 'the page has no mark' $L \
  '    if let Some(mark) = &drawn.mark {' \
  '    if let Some(mark) = drawn.mark.as_ref().filter(|_| false) {'
breaks 'the total no larger than the rest' $L \
  '            TO_PAY' \
  '            sheet.template.size'
breaks 'the total does not say which money' $T \
  '                Some(currency) => say(name, format!("{words}, {currency}"), total),' \
  '                Some(_) => say(name, words, total),'
breaks 'a refund does not say what it gives back' $S \
  'header = ["business_name", "number", "date", "credit_of", "customer"]' \
  'header = ["business_name", "number", "date", "customer"]'
breaks 'the sale is named only to who would find it' $G \
  'let doc_type = trade["doc_type"].as_str().unwrap_or_default().to_string();' \
  'if principal.actor != "owner" { trade["credit_of"] = Value::Null; } let doc_type = trade["doc_type"].as_str().unwrap_or_default().to_string();'
breaks 'any link of a document is taken for a refund'\''s' $G \
  '                and k.kind = '\''refund_of'\'' \' \
  '                and k.kind <> '\''refund_of'\'' \'
breaks 'the page'\''s amounts run together' $L \
  '                *text = apart(text);' \
  '                let _ = apart(text);'
breaks 'a quantity'\''s thousands apart' $T \
  '                amount: matches!(name.as_str(), "unit_price" | "tax" | "line_total"),' \
  '                amount: name != "description",'

if run_tests | grep -qE '^(FAIL |NOBUILD|error: could not compile)'; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks: $caught caught, $missed missed or not run"
[ $((caught+missed)) -gt 0 ] || { echo "no break matches: nothing is proved"; exit 2; }
[ "$missed" -eq 0 ] && exit 1 || exit 2
