#!/usr/bin/env bash
# A shop with many articles (milestone M8), tested: each line below breaks, on purpose, a promise of it. Every break
# must make at least one of the tests named in run_tests fail. The files are restored after each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the files it changes:
#   verification/M8/many-articles-mutations.sh
# or only the breaks whose description holds some words:
#   ONLY="the guard" verification/M8/many-articles-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
[ -f "$root/.dev/local.env" ] && . "$root/.dev/local.env"
K=migrations/0113_many_articles.sql
S=crates/ledger-mod-stock/migrations/0017_many_articles.sql
F=crates/ledger-mod-sales/migrations/0017_many_articles.sql
C=crates/ledger-mod-customers/src/reads.rs
files="$K $S $F $C"
for f in $files; do
  if ! git ls-files --error-unmatch -- "$f" >/dev/null 2>&1; then echo "$f is not known to git: stage it first" >&2; exit 64; fi
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
# a break that does not build proves nothing: it is counted as missed (the module's migrations are built into it)
# not `cargo test -q`: it prints no "test <name> ... FAILED" line (found in M5, task 1)
run_tests() {
  if ! scripts/capped cargo test -q -p ledger-kernel --test valuation --no-run >/dev/null 2>&1; then echo "NOBUILD"; return; fi
  if ! scripts/capped cargo test -q -p ledgerd --test receive_guard --test platform_files --test till_guard --no-run >/dev/null 2>&1; then echo "NOBUILD"; return; fi
  { scripts/capped cargo test -p ledger-kernel --test valuation --no-fail-fast 2>&1
    scripts/capped cargo test -p ledgerd --test receive_guard --test platform_files --no-fail-fast 2>&1
    scripts/capped cargo test -p ledgerd --test till_guard -- an_old_shop no_function_asks 2>&1; } \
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

breaks 'the lines of one article have no index' $K \
  'on kernel.entry_line (business_id, account_id, variant_id);' \
  'on kernel.entry_line (business_id, account_id);'

breaks 'an outside code is not found by its record' $K \
  'on kernel.external_id (business_id, record_id);' \
  'on kernel.external_id (business_id, record_code);'

breaks 'an item'\''s variants are not found by it' $K \
  'on kernel.item_variant (business_id, item_id);' \
  'on kernel.item_variant (business_id, status);'

breaks 'the rebuild lays the parties together' $K \
  '    select x.account_id, x.variant_id, x.currency, x.party_id,' \
  '    select x.account_id, x.variant_id, x.currency, pg_catalog.min(x.party_id::text)::uuid as party_id,' \
  '     group by x.account_id, x.variant_id, x.currency, x.party_id),' \
  '     group by x.account_id, x.variant_id, x.currency),'

breaks 'the rebuild forgets what only the lines have' $K \
  'select p.account_id, p.variant_id, p.currency, p.party_id, null, null, null, null, p.q, p.m, null, null from posted p' \
  'select p.account_id, p.variant_id, p.currency, p.party_id, null, null, null, null, p.q, p.m, null, null from posted p join kernel.balance o using (account_id, variant_id)'

breaks 'the rebuild forgets what is promised' $K \
  'null, null, null, null, null, null, h.q, h.m from pending h) x' \
  'null, null, null, null, null, null, null, null from pending h) x'

breaks 'the rebuild takes the money for the units' $K \
  'pg_catalog.max(x.posted_q) as posted_q,' \
  'pg_catalog.max(x.posted_m) as posted_q,'

breaks 'the guard reads the lines of the whole account' $S \
  'l.account_id = a.id and l.variant_id = v.id offset 0) l' \
  'l.account_id = a.id and l.variant_id::text = v.id::text offset 0) l'

breaks 'the guard takes a receipt undone for a movement' $S \
  'and not exists (select 1 from kernel.entry r where r.business_id = e.business_id and r.reverses_entry_id = e.id)' \
  'and true'

breaks 'the guard takes the delivery itself for a movement' $S \
  'and exists (select 1 from kernel.event w where w.business_id = e.business_id and w.id = e.event_id)' \
  'and true'

breaks 'the guard finds nothing that moved' $S \
  'a.kind <> '\''money'\'' offset 0) a' \
  'a.kind = '\''money'\'' offset 0) a'

breaks 'what has a cost is listed too' $S \
  'having not pg_catalog.bool_or(x.costed) and' \
  'having'

breaks 'what is there without a cost is left out' $S \
  '(pg_catalog.sum(x.q) <> 0 or pg_catalog.bool_or(x.valued))' \
  'pg_catalog.bool_or(x.valued)'

breaks 'two lines of a file are one by their SKU' $F \
  'pg_catalog.jsonb_build_array(t.item_id, t.sku, t.words) = pg_catalog.jsonb_build_array(l.item_id, l.sku, l.words)' \
  'pg_catalog.jsonb_build_array(t.item_id, t.sku) = pg_catalog.jsonb_build_array(l.item_id, l.sku)'

breaks 'a paper is not found by its number' $K \
  'on kernel.document (business_id, upper(number));' \
  'on kernel.document (business_id, upper(status));'

breaks 'a paper'\''s entries are not found by it' $K \
  'on kernel.entry (business_id, document_id) where' \
  'on kernel.entry (business_id, org_unit_id) where'

breaks 'what came in is looked for among all that was sold' $K \
  'on kernel.entry_line (business_id, values_variant_id) where values_quantity > 0;' \
  'on kernel.entry_line (business_id, values_variant_id) where values_quantity = 0;'

breaks 'the holds are looked for among all entries' $K \
  '(business_id, expires_at) where phase = '\''pending'\'';' \
  '(business_id, expires_at) where phase = '\''posted'\'';'

breaks 'the last checkpoint is looked for among all events' $K \
  'where command = '\''audit.checkpoint'\'';' \
  'where command = '\''audit.verify'\'';'

breaks 'a customer'\''s papers are not found by them' $K \
  'on kernel.document (business_id, party_id) where' \
  'on kernel.document (business_id, currency) where'

breaks 'the money that moved is asked for each entry whose event it is' $K \
  '('\''kernel.money_moved(text,text,jsonb)'\'', '\''e.event_id = kernel.current_event_id()'\'', '\''e.event_id = (select kernel.current_event_id())'\'')' \
  '('\''kernel.money_moved(text,text,jsonb)'\'', '\''e.event_id = kernel.current_event_id()'\'', '\''e.event_id = kernel.current_event_id()'\'')'

breaks 'a cost that must fit is asked for each entry whose event it is' $K \
  '('\''kernel.cost_fits(uuid,text,numeric,bigint,text,uuid)'\'', '\''e.event_id = kernel.current_event_id()'\'', '\''e.event_id = (select kernel.current_event_id())'\'')' \
  '('\''kernel.cost_fits(uuid,text,numeric,bigint,text,uuid)'\'', '\''e.event_id = kernel.current_event_id()'\'', '\''e.event_id = kernel.current_event_id()'\'')'

breaks 'what an undoing put right is asked for each entry whose event it is' $K \
  '('\''kernel.undo(jsonb)'\'', '\''e.event_id = kernel.current_event_id()'\'', '\''e.event_id = (select kernel.current_event_id())'\'')' \
  '('\''kernel.undo(jsonb)'\'', '\''e.event_id = kernel.current_event_id()'\'', '\''e.event_id = kernel.current_event_id()'\'')'

breaks 'the entry of an undone sale or invoice is looked for by the text of its key' $K \
  '('\''kernel.undo(jsonb)'\'', '\''e.id::text = done ->> '\'''\''entry_id'\'''\'''\'', '\''e.id = (done ->> '\'''\''entry_id'\'''\'')::uuid'\'')' \
  '('\''kernel.undo(jsonb)'\'', '\''e.id::text = done ->> '\'''\''entry_id'\'''\'''\'', '\''e.id::text = done ->> '\'''\''entry_id'\'''\'''\'')'

breaks 'the entry an undoing wrote is looked for by the text of its key' $K \
  '('\''kernel.reverse_entries(uuid,jsonb)'\'', '\''e.id::text = first_written ->> '\'''\''entry_id'\'''\'''\'', '\''e.id = (first_written ->> '\'''\''entry_id'\'''\'')::uuid'\'')' \
  '('\''kernel.reverse_entries(uuid,jsonb)'\'', '\''e.id::text = first_written ->> '\'''\''entry_id'\'''\'''\'', '\''e.id::text = first_written ->> '\'''\''entry_id'\'''\'''\'')'

breaks 'what a receipt settled is asked for each entry' $S \
  ''\''e.event_id = (select kernel.current_event_id())'\'');' \
  ''\''e.event_id = kernel.current_event_id()'\'');'

breaks 'what may be undone is looked for by its id too' $K \
  ''\''e.idempotency_key = reversal ->> '\'''\''event'\'''\'''\'')' \
  ''\''(e.id::text = reversal ->> '\'''\''event'\'''\'' or e.idempotency_key = reversal ->> '\'''\''event'\'''\'')'\'')'

breaks 'a sale'\''s papers are taken for a thousand' $F \
  'mod_sales.paper_family(uuid) rows 3;' \
  'mod_sales.paper_family(uuid) rows 1000;'

breaks 'the ways it was paid are taken for a thousand' $F \
  'mod_sales.ways_of(uuid, boolean) rows 3;' \
  'mod_sales.ways_of(uuid, boolean) rows 1000;'

breaks 'a customer'\''s record reads every paper' $C \
  '         where r.document_id = any (array(select d.id from papers d))' \
  '         where true'

breaks 'after a delivery all that stands without a cost is told' $S \
  'mod_stock.uncosted(b.id) u where event_seq is null' \
  'mod_stock.uncosted(b.id) u where true'

breaks 'after a delivery every article is looked at' $S \
  '     cross join lateral mod_stock.uncosted_of(x.id, x.variant_id) u' \
  '      join lateral mod_stock.uncosted(x.id) u on u.variant_id = x.variant_id'

breaks 'one article by itself goes by another rule than the list' $S \
  '     and coalesce(w.amount_minor, 0) = 0 and w.last_receipt_cost_minor is null' \
  '     and coalesce(w.amount_minor, 0) = 0 and w.last_receipt_cost_minor is null and w.variant_id is not null'

[ "$matched" -gt 0 ] || { echo "no break holds ONLY=$ONLY" >&2; exit 64; }
if run_tests | grep -qE '^(FAIL |NOBUILD|error: could not compile)'; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks: $caught caught, $missed missed or not run"
[ "$missed" -eq 0 ] && exit 1 || exit 2
