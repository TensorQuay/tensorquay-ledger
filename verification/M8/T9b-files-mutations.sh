#!/usr/bin/env bash
# A platform's payouts, refunds and first day's stock by file (milestone M8, task 9b), tested: each line below breaks, on
# purpose, a promise of the three files, or of the question about money given back that the books don't have. Every break must make
# at least one of the tests named in run_tests fail. The files are restored after each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the files it changes:
#   verification/M8/T9b-files-mutations.sh
# or only the breaks whose description holds some words:
#   ONLY="payout" verification/M8/T9b-files-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
[ -f "$root/.dev/local.env" ] && . "$root/.dev/local.env"
K=migrations/0091_platform_files.sql
M=crates/ledger-mod-sales/migrations/0010_files.sql
NP=crates/ledger-mod-sales/migrations/0015_nothing_to_place.sql
BF=crates/ledger-mod-sales/migrations/0016_before_the_first_day.sql
N=crates/ledger-mod-stock/migrations/0008_files.sql
P=crates/ledger-mod-sales/src/payouts.rs
R=crates/ledger-mod-sales/src/refunds.rs
L=crates/ledger-mod-stock/src/files.rs
C=crates/ledger-mod-sales/src/cells.rs
G=crates/ledger-gate/src/imports.rs
files="$K $M $NP $BF $N $P $R $L $C $G"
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
     || ! scripts/capped cargo test -q -p ledgerd --test platform_files --test orders --no-run >/dev/null 2>&1; then
    echo "NOBUILD"; return
  fi
  { scripts/capped cargo test -p ledgerd --test platform_files --test orders --no-fail-fast 2>&1; } \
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

breaks 'the bank'\''s net ignored' $P \
  '                            "net": money(bank.unwrap_or(net)), "source": cells.whole("source"), "currency": theirs});' \
  '                            "net": money(net), "source": cells.whole("source"), "currency": theirs});'
breaks 'the bank'\''s net said of two payouts' $P \
  '    if bank.is_some() && !alone {' \
  '    if false {'
breaks 'a payout not paid out is booked' $P \
  '        "pending" | "scheduled" | "intransit" => Standing::NotYet,' \
  '        "pending" | "scheduled" | "intransit" => Standing::InTheBank,'
breaks 'a failed payout is booked' $P \
  '        "failed" | "canceled" | "cancelled" => Standing::Failed,' \
  '        "failed" | "canceled" | "cancelled" => Standing::InTheBank,'
breaks 'a status nobody knows is booked' $P \
  '        _ => Standing::Unknown,' \
  '        _ => Standing::InTheBank,'
breaks 'a payout cut short is a duplicate' $P \
  '        ) == (rows, gross, fees, net)' \
  '        ) != (0, 0, 0, 0)'
breaks 'a payout in another currency is booked' $P \
  '    if let Some(ours) = currency.filter(|ours| !ours.eq_ignore_ascii_case(theirs)) {' \
  '    if let Some(ours) = currency.filter(|_| false) {'
breaks 'two dates in one payout' $C \
  '                Some((first, known)) if !known.eq_ignore_ascii_case(value) => {' \
  '                Some((first, known)) if false && known != value => {'
breaks 'a row without a payout is a fault though it waits' $G \
  '            match columns.nameless(page.kind.kind, &values) {' \
  '            match columns.nameless(page.kind.kind, &values).filter(|_| false) {'
breaks 'a payout'\''s rows ask nobody' $BF \
  '  perform mod_sales.payout_settle((r ->> '\''document_id'\'')::uuid, true);' \
  '  perform 1;'
breaks 'a row without its order left out of the task' $BF \
  'or (x.order_ref is not null and x.order_document_id is null' \
  'or (x.order_ref is null and x.order_document_id is null'
breaks 'a row without its order not said in the preview' $P \
  '    if !unfound.is_empty() {' \
  '    if false {'
breaks 'an order that comes later takes no row' $M \
  '       and mod_sales.order_key(t.order_ref) in (o.name_key, mod_sales.order_key(ref))' \
  '       and false'
breaks 'an order recorded again leaves its payouts behind' $M \
  '    update mod_sales.payout_transaction t set order_document_id = sale where t.business_id = b and t.order_document_id = instead_of;' \
  '    perform 1;'
breaks 'a payout under another source is booked twice' $NP \
  'd.source is distinct from ours and d.status not in' \
  'false and d.status not in'
breaks 'another platform'\''s payout of that number is this one' $P \
  '.find(|other| other["net_minor"].as_i64() == Some(net))' \
  '.find(|_| true)'
breaks 'a GST column unread in silence' $P \
  '            .any(|header| matches!(plain_word(header).as_str(), "gst" | "vat"));' \
  '            .any(|_| false);'
breaks 'the platform'\''s reserve asks a person' $BF \
  '   where x.business_id = b and x.document_id = payout and x.platform_type is not null and x.platform_type <> '\''reserved_funds'\''' \
  '   where x.business_id = b and x.document_id = payout and x.platform_type is not null'
breaks 'the platform'\''s word dropped' $BF \
  '            given -> (line - 1) ->> '\''platform_type'\'', (given' \
  '            null, (given'
breaks 'the two figures added up' $M \
  '    select greatest(coalesce(refunded, 0), coalesce((select o.refunded_minor from mod_sales.platform_order o, b' \
  '    select greatest(coalesce(refunded, 0) + coalesce((select o.refunded_minor from mod_sales.platform_order o, b'
breaks 'what an earlier file said and the payout are added up' $M \
  'where o.business_id = b.id and o.document_id = sale), 0),' \
  'where o.business_id = b.id and o.document_id = sale), 0) +'
breaks 'what this file says and the payout are added up' $M \
  '    select greatest(coalesce(refunded, 0), coalesce((select o.refunded_minor from mod_sales.platform_order o, b' \
  '    select greatest(coalesce((select o.refunded_minor from mod_sales.platform_order o, b' \
  '                    coalesce((select -pg_catalog.sum(t.amount_minor) from mod_sales.payout_transaction t, b, kernel.document p' \
  '                    coalesce(refunded, 0) + coalesce((select -pg_catalog.sum(t.amount_minor) from mod_sales.payout_transaction t, b, kernel.document p'
breaks 'an even exchange is money given back' $M \
  '    select coalesce(pg_catalog.sum(greatest(r.total_minor - coalesce(' \
  '    select coalesce(pg_catalog.sum(greatest(r.total_minor - 0 * coalesce('
breaks 'half of it closes the question' $M \
  '                   and (platform.minor > books.minor' \
  '                   and (platform.minor > books.minor and books.minor = 0'
breaks 'the question stays open after the refund' $M \
  '    update control.task t set status = '\''closed'\'', closed_event_id = kernel.current_event_id(), note = '\''the books have it'\''' \
  '    update control.task t set note = '\''the books have it'\'''
breaks 'a refund answers no question' $M \
  '  perform mod_sales.refund_settle(mod_sales.number_of(done ->> '\''of'\''));' \
  '  perform 1;'
breaks 'a refund undone asks nobody' $M \
  '  perform mod_sales.refund_settle((select mod_sales.number_of(done ->> '\''of'\'')));' \
  '  perform 1;'
breaks 'a closed question is asked again' $M \
  '          and e.command = '\''task.close'\'' and (t.subject ->> '\''platform_minor'\'')::bigint >= (s ->> '\''platform_minor'\'')::bigint) then' \
  '          and false) then'
breaks 'a higher figure asks nobody' $M \
  '          and e.command = '\''task.close'\'' and (t.subject ->> '\''platform_minor'\'')::bigint >= (s ->> '\''platform_minor'\'')::bigint) then' \
  '          and e.command = '\''task.close'\'') then'
breaks 'the same refund twice' $M \
  '    '\''source'\'', (m ->> '\''source'\'') || '\''-refunds'\'', '\''outside_ref'\'', m ->> '\''outside_ref'\'', '\''again'\'', m ->> '\''again'\'')));' \
  '    '\''effective_at'\'', mod_sales.not_future(m ->> '\''effective_at'\''))));'
breaks 'goods kept go back on the shelf with the others' $R \
  '        if restock.is_some_and(|first| first != back) {' \
  '        if false {'
breaks 'a sale with nothing left is refunded again' $R \
  '    if known["left_minor"].as_i64() == Some(0) {' \
  '    if false {'
breaks 'what is sold already is opened' $L \
  '        let free = on_hand - committed;' \
  '        let free = on_hand;'
breaks 'fewer than none opened as none' $L \
  '        if free < 0 {' \
  '        if false {'
breaks 'a place by its name not found' $L \
  '            .or(places["names"][&word].as_str())' \
  '            .or(None)'
breaks 'goods without a cost opened without a word' $L \
  '    let later = costs.contains(&false);' \
  '    let later = false;'
breaks 'a cost for one place of two' $L \
  '        .map(|place|' \
  '        .take(1).map(|place|'
breaks 'a further picture is a fault' $L \
  '        (!values.contains_key("unit_cost"))' \
  '        (values.contains_key("sku"))'
breaks 'units without a cost come in twice' $K \
  '                    and not exists (select 1 from kernel.entry u where u.business_id = b and u.reverses_entry_id = e.id)) then' \
  '                    and false) then'
breaks 'units without a cost halve one that has it' $K \
  '      if not never then' \
  '      if false then'
breaks 'a cost given with cost_later is taken' $K \
  '    if later and cost is not null then' \
  '    if false then'
breaks 'cost_later is a receipt at nothing' $K \
  ''\''quantity'\'', q::text, '\''restock'\'', later)));' \
  ''\''quantity'\'', q::text, '\''restock'\'', false)));'
breaks 'goods without a cost answer the question about one' $N \
  '     where x.business_id = b and x.kind = '\''no-cost'\'' and x.status = '\''open'\'' and not coalesce((m ->> '\''cost_later'\'')::boolean, false)' \
  '     where x.business_id = b and x.kind = '\''no-cost'\'' and x.status = '\''open'\'''
breaks 'goods are opened on their way' $N \
  'mod_stock.kind_of(a.business_id, a.id) <> '\''in-transit'\''' \
  'mod_stock.kind_of(a.business_id, a.id) <> '\''transit'\'''
breaks 'goods are opened on their way by hand' $N \
  'if way is not null then' \
  'if false then'
breaks 'a second look at the shelf is a failure' $L \
  'if !gives' \
  'if false'
breaks 'a file with the cost of what is there gives none' $L \
  'let gives = known["has_cost"] != true && values.contains_key("unit_cost");' \
  'let gives = false;'
breaks 'nobody hears that nothing was taken off' $L \
  'if !has("committed") {' \
  'if false {'
breaks 'another shop'\''s figures are read out' $M \
  ''\''asks'\'', case when kernel.in_reach(d) then' \
  ''\''asks'\'', case when true then'
breaks 'a fault doesn'\''t name the owner'\''s column' $G \
  '&& fault.column.is_none()' \
  '&& fault.column.is_some()'
breaks 'another amount under a refund'\''s id is that refund' $R \
  'if known["same_sale"] == false || total.is_some_and(|total| booked != Some(total)) {' \
  'if known["same_sale"] == false {'
breaks 'another sale under a refund'\''s id is that refund' $R \
  'if known["same_sale"] == false || total.is_some_and(|total| booked != Some(total)) {' \
  'if total.is_some_and(|total| booked != Some(total)) {'
breaks 'a refund by hand is booked again by the list' $R \
  '.find(|other| total.is_some() && other["total_minor"].as_i64() == total)' \
  '.find(|_| false)'
breaks 'what was given back beside the list isn'\''t said' $M \
  'and x.source is distinct from (m ->> '\''source'\'') || '\''-refunds'\''),' \
  'and false),'
breaks 'r1 is another refund than R1' $M \
  'and x.outside_ref = any (array[one ->> '\''id'\'', pg_catalog.upper(one ->> '\''id'\''), pg_catalog.lower(one ->> '\''id'\'')])' \
  'and x.outside_ref = one ->> '\''id'\'''
breaks 'a payout by hand is booked again by the file' $P \
  '.find(|other| other["net_minor"].as_i64() == Some(net))' \
  '.find(|_| false)'
breaks 'a payout without a source isn'\''t looked for' $NP \
  'd.source is distinct from ours and d.status not in' \
  'd.source <> ours and d.source <> '\''payouts'\'' and d.status not in'

echo "breaks: $caught caught, $missed missed or not run"
[ "$missed" -eq 0 ] && exit 1 || exit 2
