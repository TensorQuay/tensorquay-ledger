#!/usr/bin/env bash
# Stock (milestone M8, task 4; design m8-shop-track.md, section 18), tested: each line below breaks, on purpose, a
# promise of the stock module. A count's difference is taken against what was on hand at its record, from the latest
# record of a variant, once, under its row's lock taken before any kernel lock; one count is open per location; a loss
# goes to stock losses at cost, found units come in at the average; a move locks no valuation; a transfer gives no more
# than is left of it, closes when nothing is, and lands where it is sent from or arrives, never in the transit's unit;
# back-orders stay on while a location is below zero; one reorder task is open, its consumer moves its cursor only past
# what it did, and it closes the task when stock comes back; a supplier's delivery note is taken once; a receipt's unit
# cost is above zero; staff's write-offs wait for approval; stock on hand counts the locations only; the world's stock
# lines read in their long form. Every break must make at least one of the tests named in run_tests fail. The files are
# restored after each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the files it changes:
#   verification/M8/T4-stock-mutations.sh
# or only the breaks whose description holds some words: ONLY="stock on hand" verification/M8/T4-stock-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
[ -f "$root/.dev/local.env" ] && . "$root/.dev/local.env"
K=migrations/0063_stock.sql
M=crates/ledger-mod-stock/migrations/0002_stock.sql
# mod_stock.document_named is replaced in the module's 0003 (the reach fix)
M3=crates/ledger-mod-stock/migrations/0003_reach.sql
# transfer_arrive and landing are replaced in the module's 0016
M16=crates/ledger-mod-stock/migrations/0016_on_their_way.sql
LOW=crates/ledger-mod-stock/src/low.rs
FEED=crates/ledger-gate/src/module.rs
SEAM=migrations/0060_module_seam.sql
PACK=packs/domain/stock-1.1.toml
SIM=crates/ledger-sim/src/replay.rs
# task 9a restates these functions: their breaks are made where they are now
OK=migrations/0090_orders.sql
# and kernel.record_stock is restated where goods got a day of their own
RS=migrations/0102_goods_of_an_earlier_day.sql
# restated where what an undoing leaves is put right (M8)
L0104=migrations/0104_undone_goods.sql
# and what is received where goods got their tax
L0109=migrations/0109_tax_of_goods_received.sql
files="$L0109 $L0104 $K $M $M3 $M16 $LOW $FEED $SEAM $PACK $SIM $OK $RS"
for f in $files; do
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
# a break that does not build proves nothing: it is counted as missed
# not `cargo test -q`: it prints no "test <name> ... FAILED" line (found in M5, task 1)
# the service's tests run the built tql and ledger-sim: they are built first
run_tests() {
  if ! scripts/capped cargo build -q -p tql -p ledger-sim >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p ledgerd --test stock --test stock_service --no-run >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p ledger-sim --test shop_small --no-run >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p ledger-mod-stock --no-run >/dev/null 2>&1; then
    echo "NOBUILD"; return
  fi
  scripts/capped cargo test -p ledgerd --test stock --no-fail-fast 2>&1 \
    | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
  scripts/capped cargo test -p ledgerd --test stock_service --no-fail-fast 2>&1 \
    | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
  scripts/capped cargo test -p ledger-mod-stock --no-fail-fast 2>&1 \
    | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
  scripts/capped cargo test -p ledger-sim --test shop_small --no-fail-fast 2>&1 \
    | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
}

missed=0; caught=0
once() { # the text is in the file exactly once (it may span lines)
  [ "$(FROM="$2" perl -0ne 'print scalar(() = /\Q$ENV{FROM}\E/g)' "$1")" = 1 ]
}
# description, file, the text as it is (one line), the text broken; and for a break in two places (a lock moved), the
# second text as it is and broken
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

# counts
breaks "the count's difference taken at the post (counted - on hand now)" $M \
  "    from (select distinct on (cl.variant_id) v.sku, cl.counted - cl.on_hand_at_record as difference" \
  "    from (select distinct on (cl.variant_id) v.sku, cl.counted - mod_stock.on_hand_at(cl.business_id, c.location_account_id, cl.variant_id) as difference"
breaks "the post uses the first record of a variant, not the latest" $M \
  "           order by cl.variant_id, cl.seq desc) l;" "           order by cl.variant_id, cl.seq) l;"
breaks "the count's status not checked at the post" $M \
  "  if c.status <> 'open' then" "  if false then"
breaks "the count's row not locked at the post (step 0 dropped)" $M \
  "  select * into c from mod_stock.count x where x.business_id = b and x.document_id = d.id for update;" \
  "  select * into c from mod_stock.count x where x.business_id = b and x.document_id = d.id;"
# step 0 moved: the count's row (or the transfer's) locked after record_stock, not before
breaks "the post locks its count row after record_stock (step 0 moved)" $M \
  "  c mod_stock.count := mod_stock.count_locked(m ->> 'count');" \
  "  c mod_stock.count := (select x from mod_stock.count x where x.business_id = foundation.current_business() and x.document_id = (mod_stock.document_named('stock_count', m ->> 'count')).id);" \
  "    'accounts', mod_stock.accounts(), 'count', number, 'may_go_below', true, 'lines', lines));" \
  "    'accounts', mod_stock.accounts(), 'count', number, 'may_go_below', true, 'lines', lines)); c := mod_stock.count_locked(number);"
breaks "an arrival locks its transfer row after record_stock" $M16 \
  "  select * into t from mod_stock.transfer x where x.document_id = d.id and x.business_id = b for update;" \
  "  select * into t from mod_stock.transfer x where x.document_id = d.id and x.business_id = b;" \
  "  update mod_stock.transfer_line x set arrived = x.arrived + l.q" \
  "  perform 1 from mod_stock.transfer x where x.document_id = d.id and x.business_id = b for update; update mod_stock.transfer_line x set arrived = x.arrived + l.q"
breaks "the one-open-count index dropped" $M \
  "create unique index count_one_open on mod_stock.count" "create index count_one_open on mod_stock.count"
# valuation
breaks "a loss's cost to the account's cost account (values.cost_account ignored)" $L0109 \
  "                                                  'cost_account', acc ->> 'losses')));" \
  "                                                  'cost_account', null)));"
breaks "found units taken the receipt way (the last receipt's cost moves)" $L0109 \
  "'quantity', q::text, 'restock', true," "'quantity', q::text,"
breaks "a move locks valuations" $L0109 \
  "    perform kernel.write_entry(pg_catalog.jsonb_build_object('kind', 'quantity', 'lines', qlines, 'document_id', doc.id), null);" \
  "    locked_n := pg_catalog.jsonb_array_length(kernel.lock_valuations(skus)); perform kernel.write_entry(pg_catalog.jsonb_build_object('kind', 'quantity', 'lines', qlines, 'document_id', doc.id), null);"
# transfers
breaks "the transfer's left-over not checked" $M \
  "    if x.q > x.left_over then" "    if false then"
breaks "a transfer moves to arrived at its first arrival" $M16 \
  "    'close_of', mod_stock.transfer_done(d.id, lines), 'lines', lines));" "    'close_of', true, 'lines', lines));"
breaks "the transit's unit counted (a sending lands in the transit's unit)" $M16 \
  "  code := case when command = 'stock.move' then m ->> 'from'" \
  "  code := case when command = 'stock.move' and (m ->> 'by_transit')::boolean then mod_stock.setting('stock.transit_location') when command = 'stock.move' then m ->> 'from'"
breaks "a sending lands where it goes, not where it leaves from" $M16 \
  "  code := case when command = 'stock.move' then m ->> 'from'" "  code := case when command = 'stock.move' then m ->> 'to'"
breaks "the transit location's kind not checked (stock.no-transit)" $M \
  "  if not found or mod_stock.kind_of(b, a.id) <> 'in-transit' then" "  if not found then"
breaks "a count or a transfer named by its number only, not by the key of the command that made it" $M3 \
  "   where x.business_id = b and x.doc_type = doc_type and e.idempotency_key = name" \
  "   where x.business_id = b and x.doc_type = doc_type and false"
# locations
breaks "location.set doesn't check below zero" $K \
  "     where k.business_id = b and k.account_id = a.id and k.quantity_posted < 0" \
  "     where k.business_id = b and k.account_id = a.id and false"
# reorder
breaks "the reorder index dropped" $SEAM \
  "create unique index task_open_once on control.task (business_id, kind, subject_key)" \
  "create index task_open_once on control.task (business_id, kind, subject_key)"
breaks "the consumer moves its cursor before it acts" $FEED \
  "                let seq = event[\"seq\"].as_i64().unwrap_or(at);" \
  "                let seq = event[\"seq\"].as_i64().unwrap_or(at); at = seq;"
breaks "the consumer doesn't close a task when stock comes back" $LOW \
  "        (false, true) => Action::Close," "        (false, true) => Action::Nothing,"
# receipts
breaks "the receipt's outside reference left out" $L0109 \
  "    'outside_ref', case when kind = 'receipt' and m ->> 'delivery_ref' is not null" \
  "    'outside_ref', case when false"
breaks "a zero unit cost taken" $L0109 \
  "      if cost is null or cost <= 0 then" "      if cost is null or cost < 0 then"
# approval
breaks "stock-needs-approval left out of the pack (its condition never holds)" $PACK \
  'condition = "true"' 'condition = "false"'
# stock on hand
breaks "stock on hand: the measures' filter dropped (the boundaries counted)" $PACK \
  'filter = "account_kind = quantity" # the locations, before the period' '' \
  'filter = "account_kind = quantity" # the locations, in the period' ''
# the world
breaks "the world's stock line given in its short form" $SIM \
  "        .map(|(field, part)| format!(\"{field}={part}\"))" "        .map(|(_, part)| part.to_string())"

if run_tests | grep -qE '^(FAIL |NOBUILD|error: could not compile)'; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks: $caught caught, $missed missed or not run"
[ "$missed" -eq 0 ] && exit 1 || exit 2
