#!/usr/bin/env bash
# What goods cost is not moved unasked (milestone M8, stock 1.3), tested: each line below breaks a promise of it, on
# purpose. Every break must make at least one of the tests named in run_tests fail. The files are restored after each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the files it changes:
#   verification/M8/receive-guard-mutations.sh
# or only the breaks whose description holds some words:
#   ONLY="the point" verification/M8/receive-guard-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
[ -f "$root/.dev/local.env" ] && . "$root/.dev/local.env"
K=crates/ledger-mod-stock/migrations/0009_receive_guard.sql
P=packs/domain/stock-1.3.toml
A=crates/ledger-mod-stock/src/lib.rs
MANY=crates/ledger-mod-stock/migrations/0017_many_articles.sql
# mod_stock.cost_until_now is restated where the yes of an owner alone counts
ONCE=crates/ledger-mod-stock/migrations/0018_a_price_asked_once.sql
files="$ONCE $K $P $A $MANY"
for f in $files; do
  if ! git ls-files --error-unmatch -- "$f" >/dev/null 2>&1; then echo "$f is not known to git: stage it first" >&2; exit 64; fi
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
# a break that does not build proves nothing: it is counted as missed (the module's migrations are built into it). One test program,
# and with it the ledgerd it starts: `--tests` would link every one of the package for each break
# not `cargo test -q`: it prints no "test <name> ... FAILED" line (found in M5, task 1)
run_tests() {
  if ! scripts/capped cargo test -q -p ledgerd --test receive_guard --no-run >/dev/null 2>&1; then
    echo "NOBUILD"; return
  fi
  scripts/capped cargo test -p ledgerd --test receive_guard --no-fail-fast 2>&1 \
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

breaks 'the point is one the asker moves' $ONCE \
  'order by r.another desc, case when r.another then -r.seq else r.seq end' \
  'order by r.seq desc'
breaks 'without another, the last receipt is the point' $ONCE \
  'case when r.another then -r.seq else r.seq end' \
  '-r.seq'
breaks 'of others, the first is the point' $ONCE \
  'case when r.another then -r.seq else r.seq end' \
  'r.seq'
breaks 'an agent is somebody else' $ONCE \
  'coalesce(w.on_behalf_of, w.actor_id) <> $2 or' \
  'w.actor_id <> $2 or'
breaks 'an agent is asked as itself' $K \
  'select coalesce(a.principal_id, a.id) into person' \
  'select a.id into person'
breaks 'a yes moves nothing' $ONCE \
  ' or coalesce((w.approved_by <> $2 or w.nobody_else) and w.about_cost, false) as another' \
  ' as another'
breaks 'any yes moves the point' $ONCE \
  'coalesce((w.approved_by <> $2 or w.nobody_else) and w.about_cost, false)' \
  '(w.approved_by is not null)'
breaks 'the point is one of a receipt undone' $ONCE \
  'and not exists (select 1 from kernel.entry r where r.business_id = b.id and r.reverses_entry_id = x.id)' \
  'and true'
breaks 'an opening is no receipt' $ONCE \
  'x.command in ('\''stock.receive'\'', '\''stock.open'\'')' \
  'x.command in ('\''stock.receive'\'')'
breaks 'two lines of one receipt: the plain mean' $ONCE \
  'select pg_catalog.sum((l ->> '\''quantity'\'')::numeric * (l ->> '\''unit_cost'\'')::numeric)' \
  'select pg_catalog.avg((l ->> '\''unit_cost'\'')::numeric) * pg_catalog.sum((l ->> '\''quantity'\'')::numeric)'
breaks 'only dearer is far' $K \
  'greatest(x.cost / x.until_now, x.until_now / x.cost)' \
  '(x.cost / x.until_now)'
breaks 'only cheaper is far' $K \
  'greatest(x.cost / x.until_now, x.until_now / x.cost)' \
  '(x.until_now / x.cost)'
breaks 'the nearest line counts' $K \
  'select pg_catalog.max(greatest(' \
  'select pg_catalog.min(greatest('
breaks 'rounded to the nearest' $K \
  'pg_catalog.ceil(coalesce(moved, 0) * 10000) / 10000' \
  'pg_catalog.round(coalesce(moved, 0), 2)'
breaks 'a first cost: new goods are asked about' $K \
  'filter (where x.until_now is null and mod_stock.moved_before(x.sku))' \
  'filter (where x.until_now is null)'
breaks 'a first cost: goods with a cost are asked about' $K \
  'filter (where x.until_now is null and mod_stock.moved_before(x.sku))' \
  'filter (where mod_stock.moved_before(x.sku))'
breaks 'a first cost: the undoing itself moved them' $MANY \
  'e.phase = '\''posted'\'' and e.reverses_entry_id is null' \
  'e.phase = '\''posted'\'''
breaks 'a first cost: what was undone moved them' $MANY \
  'and not exists (select 1 from kernel.entry r where r.business_id = e.business_id and r.reverses_entry_id = e.id)' \
  'and true'
breaks 'a receipt waits only from three times' $P \
  'condition = "cost_moved > 2" # a receipt by staff' \
  'condition = "cost_moved > 3" # a receipt by staff'
breaks 'a receipt at twice waits' $P \
  'condition = "cost_moved > 2" # a receipt by staff' \
  'condition = "cost_moved >= 2" # a receipt by staff'
breaks 'an agent far from the cost passes' $P \
  'roles = ["staff", "back-office-agent"] # a receipt far from its cost' \
  'roles = ["staff"] # a receipt far from its cost'
breaks 'staff far from the cost are only warned' $P \
  'effect = "approval" # a receipt far from its cost' \
  'effect = "warn" # a receipt far from its cost'
breaks 'a first cost passes' $P \
  'condition = "first_cost > 0" # a first cost' \
  'condition = "first_cost > 1" # a first cost'
breaks 'an agent gives a first cost' $P \
  'roles = ["staff", "back-office-agent"] # a first cost' \
  'roles = ["staff"] # a first cost'
breaks 'a manager is stopped' $P \
  'effect = "warn" # a manager'\''s receipt' \
  'effect = "approval" # a manager'\''s receipt'
breaks 'a manager is warned at each receipt' $P \
  'condition = "cost_moved > 2" # a manager'\''s receipt' \
  'condition = "cost_moved > 0" # a manager'\''s receipt'
breaks 'the owner is not warned' $P \
  'roles = ["manager", "owner"] # a manager'\''s receipt' \
  'roles = ["manager"] # a manager'\''s receipt'
breaks 'an opening is not warned of' $P \
  'condition = "cost_moved > 2" # an opening' \
  'condition = "cost_moved > 200" # an opening'
breaks 'an agent undoes a receipt' $P \
  'undoes_trade > 0" # an agent'\''s undoing' \
  'undoes_trade > 1" # an agent'\''s undoing'
breaks 'how far it is, is of no class' $A \
  'class: Some(COST),' \
  'class: None,'
breaks 'an opening tells no fact' $A \
  'OPEN => vec![COST_MOVED],' \
  'OPEN => Vec::new(),'

if run_tests | grep -qE '^(FAIL |NOBUILD|error: could not compile)'; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks: $caught caught, $missed missed or not run"
[ "$missed" -eq 0 ] && exit 1 || exit 2
