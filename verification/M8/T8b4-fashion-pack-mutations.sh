#!/usr/bin/env bash
# The exchange settings and the fashion pack (milestone M8, task 8b-4; design m8-shop-track.md, sections 25.2.2 and
# 25.2.3), tested: each line below breaks, on purpose, a promise of it. The sales module reads two dated settings on the
# exchange's own day, in the business's zone, before it calls the kernel: the window (more days than it after the
# sale's day is refused, the 14th day taken) and the same item (every new line the item of a line given back, a
# return's item its sale line's). Unset is no check. The fashion pack defines both (14 and true, the window 7 to 30)
# and its measures. Every break must make at least one of the tests named in run_tests fail. The files are restored
# after each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the files it changes:
#   verification/M8/T8b4-fashion-pack-mutations.sh
# or only the breaks whose description holds some words:
#   ONLY="window" verification/M8/T8b4-fashion-pack-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
[ -f "$root/.dev/local.env" ] && . "$root/.dev/local.env"
M=crates/ledger-mod-sales/migrations/0006_exchange_settings.sql
P=packs/trade/fashion-retail-1.0.toml
# task 9b restates these functions: their breaks are made where they are now
PM=crates/ledger-mod-sales/migrations/0010_files.sql
files="$M $P $PM"
for f in $files; do
  if ! git ls-files --error-unmatch -- "$f" >/dev/null 2>&1; then echo "$f is not known to git: stage it first" >&2; exit 64; fi
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
# a break that does not build proves nothing: it is counted as missed (the module's migrations are built into it)
# not `cargo test -q`: it prints no "test <name> ... FAILED" line (found in M5, task 1)
run_tests() {
  if ! scripts/capped cargo build -q -p ledgerd >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p ledgerd --test fashion --no-run >/dev/null 2>&1; then
    echo "NOBUILD"; return
  fi
  scripts/capped cargo test -p ledgerd --test fashion --no-fail-fast 2>&1 \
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

# the sales module's checks
breaks 'the window read on today, not the exchange'\''s day' $PM \
  "kernel.sale_setting('sales.exchange_window_days', day)" \
  "kernel.sale_setting('sales.exchange_window_days', (pg_catalog.now() at time zone zone)::date)"
breaks 'the sale'\''s day taken as the exchange'\''s' $PM \
  "sold_on := (sale.effective_at at time zone zone)::date;" \
  "sold_on := day;"
breaks 'the window >=: the 14th day refused' $PM \
  "day - sold_on > window_days::integer then" \
  "day - sold_on >= window_days::integer then"
breaks 'the days counted in UTC' $PM \
  "day := (coalesce(given_at::timestamptz, pg_catalog.clock_timestamp()) at time zone zone)::date;" \
  "day := (coalesce(given_at::timestamptz, pg_catalog.clock_timestamp()) at time zone 'UTC')::date;" \
  "sold_on := (sale.effective_at at time zone zone)::date;" \
  "sold_on := (sale.effective_at at time zone 'UTC')::date;"
breaks 'unset read as 0 days' $PM \
  "if coalesce(window_days, '') <> '' and day - sold_on > window_days::integer then" \
  "if day - sold_on > coalesce(nullif(window_days, ''), '0')::integer then"
breaks 'the same item unset read as true' $PM \
  "if kernel.sale_setting('sales.exchange_same_item', day) = 'true'" \
  "if coalesce(kernel.sale_setting('sales.exchange_same_item', day), 'true') = 'true'"
breaks 'the same-item check any for all' $PM \
  "       order by x.n limit 1;" \
  "       order by x.n limit 1; if exists (select 1 from pg_catalog.jsonb_array_elements(m -> 'lines') y join kernel.item_variant w on w.business_id = b and pg_catalog.upper(w.sku) = pg_catalog.upper(y ->> 'sku') join kernel.item j on j.business_id = b and j.id = w.item_id where j.code = any (given_back)) then taken := null; end if;"
breaks 'a return'\''s item taken as its SKU' $PM \
  "      select i.code from pg_catalog.jsonb_array_elements(m -> 'returns') r" \
  "      select v.sku from pg_catalog.jsonb_array_elements(m -> 'returns') r" \
  "       group by i.code order by i.code);" \
  "       group by v.sku order by v.sku);"
breaks 'the checks after the kernel'\''s call' $PM \
  "  select z.time_zone into zone from foundation.business z where z.id = b;" \
  "  perform kernel.record_exchange(pg_catalog.jsonb_strip_nulls(pg_catalog.jsonb_build_object('of', m ->> 'of', 'returns', m -> 'returns', 'lines', m -> 'lines', 'location', m ->> 'location', 'payments', m -> 'payments', 'effective_at', given_at))); select z.time_zone into zone from foundation.business z where z.id = b;" \
  "  done := kernel.record_exchange(pg_catalog.jsonb_strip_nulls(pg_catalog.jsonb_build_object(" \
  "  done := pg_catalog.jsonb_build_object('refund', (select max(d.number) from kernel.document d where d.business_id = b and d.doc_type = 'refund'), 'sale', (select max(d.number) from kernel.document d where d.business_id = b and d.doc_type = 'sale')) || (pg_catalog.jsonb_strip_nulls(pg_catalog.jsonb_build_object("

# the fashion pack
breaks 'the pack'\''s default not 14' $P \
  'default = "14"' \
  'default = "30"'
breaks 'the window'\''s list wider than 7 to 30' $P \
  'shape = "choice:7|8|' \
  'shape = "choice:6|7|8|'
breaks 'units_received'\''s sign dropped' $P \
  'expression = "0 - units_received_in"' \
  'expression = "units_received_in"'
breaks 'weeks of cover over one week'\''s sales, not four' $P \
  'expression = "(on_hand_start + on_hand_change) / (sold_4w / 4)"' \
  'expression = "(on_hand_start + on_hand_change) / sold_4w"'

# Not here: the lock order (the sale's row locked by the module, then again by the kernel in the same transaction: no
# test can see a second lock taken by the same transaction); sold_4w's 28 days and sell-through's on_hand_start (the
# tests receive and sell in one day, so a wider or narrower window and an empty start change nothing they see: the
# measures' own windows are 8b-1's, tested there).

if run_tests | grep -qE '^(FAIL |NOBUILD|error: could not compile)'; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks: $caught caught, $missed missed or not run"
[ "$missed" -eq 0 ] && exit 1 || exit 2
