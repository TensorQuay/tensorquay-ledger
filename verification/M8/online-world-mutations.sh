#!/usr/bin/env bash
# The online shop's weeks (milestone M8, tasks 10a and 10b: `shop-online`), tested: each line below breaks, on purpose, a promise of the files
# a platform writes, in the ledger or in the world itself. The world must see each of them, from outside, by its accounts, its shelves, its
# days or its questions. The files are restored after each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the files it changes:
#   verification/M8/online-world-mutations.sh
# or only the breaks whose description holds some words:
#   ONLY="restock" verification/M8/online-world-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
[ -f "$root/.dev/local.env" ] && . "$root/.dev/local.env"
G=crates/ledger-gate/src/lib.rs
O=crates/ledger-mod-sales/src/orders.rs
R=crates/ledger-mod-sales/src/refunds.rs
Y=crates/ledger-mod-sales/src/payouts.rs
K=migrations/0090_orders.sql
KNOWN=crates/ledger-mod-sales/migrations/0013_known_orders.sql
T=crates/ledger-mod-sales/migrations/0010_files.sql
W=crates/ledger-sim/src/platform.rs
files="$G $O $R $Y $K $KNOWN $T $W"
for f in $files; do
  if ! git ls-files --error-unmatch -- "$f" >/dev/null 2>&1; then echo "$f is not known to git: stage it first" >&2; exit 64; fi
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
# a break that does not build proves nothing: it is counted as missed (the module's migrations are built into it)
# not `cargo test -q`: it prints no "test <name> ... FAILED" line (found in M5, task 1)
run_tests() {
  if ! scripts/capped cargo build -q -p ledgerd -p tql -p ledger-sim >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p ledger-sim --test platform --no-run >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p ledgerd --test online_world --no-run >/dev/null 2>&1; then echo "NOBUILD"; return; fi
  { scripts/capped cargo test -p ledger-sim --test platform --no-fail-fast 2>&1
    scripts/capped cargo test -p ledgerd --test online_world --no-fail-fast 2>&1; } \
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

# two things hold it: a row's refusal isn't kept, and one that was kept is not asked. Both are opened
breaks 'a refusal of a row is kept, and answered' $G \
  'let of_a_row = ledger_control::imports::is_row_key(key);' \
  'let of_a_row = false;' \
  'if ledger_control::imports::is_row_key(key) {' \
  'if key.is_empty() {'
breaks 'a sale stands on the day the order was made' $O \
  '            .moment("paid_at")?' \
  '            .moment("created_at")?'
breaks 'an order not paid is booked' $O \
  '            "pending" | "authorized" | "partiallypaid" => Err(Stop::Skip("not paid yet".into())),' \
  '            "pending" | "authorized" | "partiallypaid" => Ok(()),'
breaks 'goods that were kept lie on the shelf' $R \
  '"restock": restock.unwrap_or(false)' \
  '"restock": true'
breaks 'a payout still on its way is in the bank' $Y \
  '        "pending" | "scheduled" | "intransit" => Standing::NotYet,' \
  '        "pending" | "scheduled" | "intransit" => Standing::InTheBank,'
breaks 'the tax the platform states is not taken' $K \
  '    tax := stated;' \
  '    tax := worked_tax;'
breaks 'shipped is not kept' $KNOWN \
  '      update mod_sales.platform_order o set shipped_on = (one ->> '\''shipped_on'\'')::date, shipped_event_id = kernel.current_event_id()' \
  '      update mod_sales.platform_order o set shipped_on = null, shipped_event_id = null'
breaks 'somebody is asked about every tax' $T \
  'if pg_catalog.abs(differs) > 1 then' \
  'if pg_catalog.abs(differs) >= 0 then'
breaks 'the world: every refund puts its goods back' $W \
  '(sent + pick(4, 8) * DAY - 60, pick(1, 4) != 1)' \
  '(sent + pick(4, 8) * DAY - 60, pick(1, 4) != 0)'
breaks 'the world: no total is written wrong' $W \
  '_ if made > WEEK && !self.orders.iter().any(|one| one.broken) => order.broken = true,' \
  '_ if made > WEEK && !self.orders.iter().any(|one| one.broken) => order.broken = false,'
breaks 'the world: the key forgets a delivery' $W \
  '                books.receives(&self.articles[*article].code, *pieces, *cost)?;' \
  '                books.receives(&self.articles[*article].code, *pieces - 1, *cost)?;'
breaks 'the world: the key does not say which orders wait' $W \
  'let waits = (short.iter())' \
  'let waits = (short.iter().take(0))'
breaks 'the world: the key forgets what the first goods were worth' $W \
  'self.add("OPENING", -article.opening * article.cost);' \
  'self.add("OPENING", 0);'

[ "$matched" -gt 0 ] || { echo "no break holds ONLY=$ONLY" >&2; exit 64; }
if run_tests | grep -qE '^(FAIL |NOBUILD|error: could not compile)'; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks: $caught caught, $missed missed or not run"
[ "$missed" -eq 0 ] && exit 1 || exit 2
