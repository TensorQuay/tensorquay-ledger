#!/usr/bin/env bash
# A platform's orders by file (milestone M8, task 9a), tested: each line below breaks, on purpose, a promise of the import, of a
# sale with shipping and a stated tax, or of a reference recorded once more. Every break must make at least one of the tests
# named in run_tests fail. The files are restored after each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the files it changes:
#   verification/M8/T9a-orders-mutations.sh
# or only the breaks whose description holds some words:
#   ONLY="tax" verification/M8/T9a-orders-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
[ -f "$root/.dev/local.env" ] && . "$root/.dev/local.env"
K=migrations/0090_orders.sql
# and the registration for tax restates sale_lines and record_payout
L0098=migrations/0098_registered_for_tax.sql
M=crates/ledger-mod-sales/migrations/0009_orders.sql
O=crates/ledger-mod-sales/src/orders.rs
G=crates/ledger-gate/src/imports.rs
C=crates/ledger-control/src/imports.rs
W=crates/ledger-mod-stock/migrations/0007_again.sql
S=crates/ledger-services/src/imports.rs
L=crates/ledger-mod-sales/src/lib.rs
P=packs/domain/sales-1.5.toml
# task 9b restates these functions: their breaks are made where they are now
PK=migrations/0091_platform_files.sql
PM=crates/ledger-mod-sales/migrations/0010_files.sql
Y=migrations/0093_products.sql
DAY=crates/ledger-mod-stock/migrations/0012_earlier_day.sql
# restated where a cost got its own day (M8)
NOW=crates/ledger-mod-stock/migrations/0013_cost_on_its_day.sql
# restated where what an undoing leaves is put right (M8)
L0104=migrations/0104_undone_goods.sql
KNOWN=crates/ledger-mod-sales/migrations/0013_known_orders.sql
# M8: what a closed shop sold; it restates functions of the files above, and their breaks point there
L0112=migrations/0112_closed_shops_sales.sql
files="$L0104 $NOW $DAY $Y $K $M $O $G $C $W $S $L $P $PK $PM $L0098 $KNOWN $L0112"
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
     || ! scripts/capped cargo test -q -p ledgerd --test orders --no-run >/dev/null 2>&1; then
    echo "NOBUILD"; return
  fi
  { scripts/capped cargo test -p ledgerd --test orders --no-fail-fast 2>&1; } \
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

breaks 'a reversed document keeps its reference' $K \
  '  where source is not null and status not in ('\''reversed'\'', '\''voided'\'');' \
  '  where source is not null;'
breaks 'a reversed reference comes back by itself' $K \
  '    if earlier.status in ('\''reversed'\'', '\''voided'\'') and again is null then' \
  '    if false then'
breaks 'again names any document' $K \
  '    if again is not null and (earlier.id is null or not kernel.in_reach(earlier) or pg_catalog.upper(earlier.number) <> pg_catalog.upper(again)) then' \
  '    if false then'
breaks 'the look for the earlier one takes the undone first' $K \
  '     order by (x.status not in ('\''reversed'\'', '\''voided'\'')) desc, x.id desc limit 1;' \
  '     order by x.id limit 1;'
breaks 'a payout reversed is a duplicate for ever' $L0098 \
  '     and d.status not in ('\''reversed'\'', '\''voided'\'');' \
  '     and true;'
breaks 'a delivery'\''s again is dropped' $NOW \
  ''\''again'\'', m ->> '\''again'\'',' \
  ''\''again'\'', null,'
breaks 'the order'\''s discount is taken off its shipping' $L0098 \
  '  shares := kernel.sale_spread(order_discount, nets[1:goods]);' \
  '  shares := kernel.sale_spread(order_discount, nets[1:n]);'
breaks 'shipping on the sales'\'' account' $K \
  '      '\''account'\'', ship_acc.code, '\''amount_minor'\'', -ship_net, '\''currency'\'', ship_acc.currency));' \
  '      '\''account'\'', sales_acc.code, '\''amount_minor'\'', -ship_net, '\''currency'\'', sales_acc.currency));'
breaks 'the stated tax ignored' $K \
  '    tax := stated;' \
  '    tax := worked_tax;'
breaks 'the stated tax all on no line' $K \
  '      dlines := pg_catalog.jsonb_set(dlines, array[(taxed[i] - 1)::text, '\''tax_minor'\''], pg_catalog.to_jsonb(shares[i]));' \
  '      dlines := dlines;'
breaks 'a stated tax without a source' $K \
  '    if s ->> '\''source'\'' is null then' \
  '    if false then'
breaks 'a charge given back in part' $L0112 \
  '    if ol.variant_id is null and q <> ol.quantity then' \
  '    if false then'
breaks 'a charge given back from the sales'\'' account' $L0112 \
  '      '\''account'\'', ship_acc.code, '\''amount_minor'\'', gave_net, '\''currency'\'', ship_acc.currency));' \
  '      '\''account'\'', sales_acc.code, '\''amount_minor'\'', gave_net, '\''currency'\'', sales_acc.currency));'
breaks 'a group is one row' $Y \
  '                     else pg_catalog.min(e.row_no) over (partition by pg_catalog.upper(e.name)) end as first_row' \
  '                     else e.row_no end as first_row'
breaks 'the same file says done of a reversed order' $Y \
  '                         and d.status in ('\''reversed'\'', '\''voided'\'') and kernel.in_reach(d)))' \
  '                         and false))'
breaks 'a name taken twice' $PM \
  '       and d.status not in ('\''reversed'\'', '\''voided'\'') and d.outside_ref is distinct from m ->> '\''outside_ref'\'' limit 1;' \
  '       and false limit 1;'
breaks 'a name taken in every source' $PM \
  '     where o.business_id = b and o.source = m ->> '\''source'\'' and o.name_key = mod_sales.order_key(m ->> '\''order_name'\'')' \
  '     where o.business_id = b and o.name_key = mod_sales.order_key(m ->> '\''order_name'\'')'
breaks 'an order found by its id alone' $M \
  '     where o.business_id = b and o.name_key = key and o.source = source' \
  '     where false and o.business_id = b'
breaks 'the last look is the first' $M \
  '  if source is not null then' \
  '  select d.id into made from kernel.document d where d.business_id = b and d.number like '\''%'\'' || word; if found then return made; end if; if source is not null then'
breaks 'the sign is part of the name' $M \
  '  select nullif(pg_catalog.upper(pg_catalog.btrim(pg_catalog.ltrim(pg_catalog.btrim(name), '\''#'\''))), '\'''\'')' \
  '  select nullif(pg_catalog.upper(pg_catalog.btrim(name)), '\'''\'')'
breaks 'a cent asks a person' $PM \
  '  if pg_catalog.abs(differs) > 1 then' \
  '  if pg_catalog.abs(differs) > 0 then'
breaks 'more than a cent asks nobody' $PM \
  '  if pg_catalog.abs(differs) > 1 then' \
  '  if false then'
breaks 'a question asked every day' $KNOWN \
  '                                                    and t.subject -> '\''figures'\'' = one -> '\''ask'\'' -> '\''figures'\'') then' \
  '                                                    and t.status = '\''open'\'') then'
breaks 'other figures ask nobody' $KNOWN \
  '                                                    and t.subject -> '\''figures'\'' = one -> '\''ask'\'' -> '\''figures'\'') then' \
  '                                                    ) then'
breaks 'shipped is not kept' $KNOWN \
  '      update mod_sales.platform_order o set shipped_on = (one ->> '\''shipped_on'\'')::date, shipped_event_id = kernel.current_event_id()' \
  '      update mod_sales.platform_order o set shipped_on = null, shipped_event_id = null'
breaks 'the tax on top is not seen' $M \
  '              then f.taxes::numeric > 0 and f.subtotal::numeric + f.shipping::numeric + f.taxes::numeric = f.total::numeric' \
  '              then false'
breaks 'an order that doesn'\''t add up is booked' $O \
  '        if subtotal + shipping != total || discount < 0 || taxes > total {' \
  '        if false {'
breaks 'the sum asked only of an order with tax' $O \
  '        if subtotal + shipping != total || discount < 0 || taxes > total {' \
  '        if taxes > 0 && subtotal + shipping != total || discount < 0 || taxes > total {'
breaks 'what was given back is not read' $O \
  '        if cancelled && left > 0 && back == whole && !self.group.done && !number.is_empty() {' \
  '        if cancelled && left > 0 && !self.group.done && !number.is_empty() {'
breaks 'cancelled with nothing given back asks nobody' $PM \
  '                        or (platform.minor = 0 and (coalesce(was_cancelled, false) or coalesce(o.cancelled, false)) and kernel.refund_left(d.id) > 0)))' \
  '                        or false))'
breaks 'an order cancelled before it came in is booked' $O \
  '            if cancelled && back == total && !self.shipped() {' \
  '            if false {'
breaks 'the day it was made, not paid' $O \
  '            .moment("paid_at")?' \
  '            .moment("created_at")?'
breaks 'the order under another source not looked at' $O \
  '            if let Some(other) = known["elsewhere"].as_str() {' \
  '            if let Some(other) = known["nowhere"].as_str() {'
breaks 'another platform'\''s order is this one' $PM \
  '         and x.outside_ref = one ->> '\''id'\'' and x.total_minor = (one ->> '\''total_minor'\'')::bigint and x.status not in ('\''reversed'\'', '\''voided'\'')' \
  '         and x.outside_ref = one ->> '\''id'\'' and x.status not in ('\''reversed'\'', '\''voided'\'')'
breaks 'a change is only shown' $O \
  '            plan.settle = Some(json!({"ask": ask}));' \
  '            let _ = ask;'
breaks 'other goods at the same total are no change' $O \
  '        if total == whole && theirs.as_ref().is_none_or(|goods| *goods == held) {' \
  '        if total == whole {'
breaks 'an order sent abroad is taxed as at home' $O \
  '                .filter(|_| taxed && taxes == 0);' \
  '                .filter(|_| false);'
breaks 'the platform'\''s own Source is the mapping'\''s' $G \
  '        .filter(|target| !columns.is_some_and(|columns| columns.file_only(&target.field)))' \
  '        .filter(|_| columns.is_some() || columns.is_none())'
breaks 'a command that failed leaves its question' $G \
  '                .filter(|one| !matches!(one.what, RowPlan::Command(_) | RowPlan::Held(_)))' \
  '                .filter(|one| !matches!(one.what, RowPlan::Held(_)))'
breaks 'till sales of two shops leave one shelf' $O \
  '            if tills.len() > 1 {' \
  '            if false {'
breaks 'an order in another currency is booked' $O \
  '        if currency.is_some_and(|ours| !ours.eq_ignore_ascii_case(theirs)) {' \
  '        if false {'
breaks 'two ways to pay booked as one' $O \
  '        if word.contains(" + ") {' \
  '        if false {'
breaks 'an order not paid is booked' $O \
  '            "pending" | "authorized" | "partiallypaid" => Err(Stop::Skip("not paid yet".into())),' \
  '            "pending" | "authorized" | "partiallypaid" => Ok(()),'
breaks 'a status nobody knows is booked' $O \
  '            "paid" | "partiallyrefunded" | "refunded" => Ok(()),' \
  '            "paid" | "partiallyrefunded" | "refunded" | "teapot" => Ok(()),'
breaks 'a line not taxable is taxed' $O \
  '            let taxed = !values' \
  '            let taxed = true || !values'
breaks 'a cancelled order is on the shelf again though shipped' $O \
  '            "of": number, "lines": known["left"], "restock": !shipped,' \
  '            "of": number, "lines": known["left"], "restock": true,'
breaks 'two orders of one name are one' $O \
  '        if ids.len() > 1 {' \
  '        if false {'
breaks 'skipped is recorded as failed' $G \
  '                | RowPlan::Skipped(_) => "skipped",' \
  '                | RowPlan::Skipped(_) => "failed",'
breaks 'the record is planned without the fields' $G \
  '    let fields = if kind.group_by.is_some() {' \
  '    let fields = if false {'
breaks 'only the first row of a group is recorded' $G \
  '                Some(group) => group.kept.clone(),' \
  '                Some(group) => group.kept[..1].to_vec(),'
breaks 'an order that is done has no name when its cells are gone' $Y \
  '           case when x.cells is null then x.key' \
  '           case when x.cells is null then null'
breaks 'the key of a new kind without the kind' $C \
  '    if kind.keyed {' \
  '    if false {'
breaks 'the key of an old kind has its kind' $C \
  '    if kind.keyed {' \
  '    if true {'
breaks 'what an order warns of is lost in the preview' $S \
  'warned(&mut one, &would);' \
  'let _ = &would;'
breaks 'what an order warned of is lost once it is applied' $S \
  'warned(&mut one, &ran);' \
  'let _ = &ran;'
breaks 'the warnings are not counted' $S \
  '*lines.entry(name.to_string()).or_insert(0) += 1;' \
  'let _ = name;'
breaks 'whose file it is isn'\''t said' $S \
  '"uploaded_by": plan.uploaded_by,' \
  '"uploaded_by": Value::Null,'
breaks 'a file of orders holds nobody'\''s name' $O \
  '    personal: true,' \
  '    personal: false,'
breaks 'a preview of people'\''s cells is not written down' $G \
  'if known.personal && shown {' \
  'if false && shown {'
breaks 'an id a spreadsheet rounded is taken' $O \
  '.find(|order| rounded(order.id()))' \
  '.find(|_| false)'
breaks 'one id under two names in a file is two orders'\''' $O \
  '.filter(|names| names.len() > 1)' \
  '.filter(|names| names.len() > 9)'
breaks 'one id under another name than the books'\'' is that order' $PM \
  'and o.name_key <> mod_sales.order_key(one ->> '\''name'\'')' \
  'and false'
breaks 'a new order given back in part asks nobody' $O \
  'if cancelled || back > 0 {' \
  'if cancelled {'
breaks 'a known order given back in part asks nobody' $PM \
  'platform.minor > books.minor' \
  'false'
breaks 'what the books gave back is asked about' $PM \
  'platform.minor > books.minor' \
  'platform.minor > 0'
breaks 'a file that can'\''t say what was given back is taken' $O \
  'if !has("refunded") && !mapping.fixed.contains_key("refunded") {' \
  'if false {'
breaks 'a tax typed too low is nobody'\''s business' $P \
  'condition = "tax_short > 0" # a stated tax' \
  'condition = "tax_short > 1000" # a stated tax'
breaks 'a cent of tax is a difference' $L \
  'if short > 1 { short } else { 0 }' \
  'if short > 0 { short } else { 0 }'
breaks 'every row says that it is of another day' $S \
  '&& warning["rule"] != RECORDED_FOR_ANOTHER_DAY' \
  '&& true'

echo "breaks: $caught caught, $missed missed or not run"
[ "$missed" -eq 0 ] && exit 1 || exit 2
