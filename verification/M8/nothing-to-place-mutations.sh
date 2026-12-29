#!/usr/bin/env bash
# Payout rows that come to nothing ask nobody (milestone M8), tested: each line below breaks, on purpose, a promise of it. Every break
# must make at least one of the tests named in run_tests fail. The files are restored after each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the files it changes:
#   verification/M8/nothing-to-place-mutations.sh
# or only the breaks whose description holds some words:
#   ONLY="another platform" verification/M8/nothing-to-place-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
[ -f "$root/.dev/local.env" ] && . "$root/.dev/local.env"
M=crates/ledger-mod-sales/migrations/0016_before_the_first_day.sql
P=crates/ledger-mod-sales/src/payouts.rs
files="$M $P"
for f in $files; do
  if ! git ls-files --error-unmatch -- "$f" >/dev/null 2>&1; then echo "$f is not known to git: stage it first" >&2; exit 64; fi
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
# a break that does not build proves nothing: it is counted as missed (the module's migrations are built into it)
# not `cargo test -q`: it prints no "test <name> ... FAILED" line (found in M5, task 1)
run_tests() {
  if ! scripts/capped cargo test -q -p ledgerd --test platform_files --no-run >/dev/null 2>&1; then echo "NOBUILD"; return; fi
  scripts/capped cargo test -p ledgerd --test platform_files --no-fail-fast 2>&1 \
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

breaks 'what comes to nothing is asked about' $M \
  'and mod_sales.of_no_order(platform, x.order_ref) is distinct from' \
  'and mod_sales.of_no_order(null, x.order_ref) is distinct from'
breaks 'most of it given back is all of it' $M \
  "'minor', pg_catalog.sum(t.amount_minor), 'refund'" \
  "'minor', pg_catalog.round(pg_catalog.sum(t.amount_minor) / 100), 'refund'"
breaks 'the earlier payout goes on asking' $M \
  '     where x.document_id <> (r ->> '\''document_id'\'')::uuid order by x.document_id' \
  '     where x.document_id = (r ->> '\''document_id'\'')::uuid order by x.document_id'
breaks 'another platform'\''s order of the same name counts' $M \
  'p.id = t.document_id and p.source = platform and p.status' \
  'p.id = t.document_id and p.source is not null and p.status'
breaks 'the preview asks what the payout does not' $P \
  'if !nothing(order)? {' \
  'if !nothing(order)? || !order.is_empty() {'
breaks 'the preview forgets the payouts before' $P \
  'let before = &held["before"][order];' \
  'let before = &held["after"][order];'

[ "$matched" -gt 0 ] || { echo "no break holds ONLY=$ONLY" >&2; exit 64; }
if run_tests | grep -qE '^(FAIL |NOBUILD|error: could not compile)'; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks: $caught caught, $missed missed or not run"
[ "$missed" -eq 0 ] && exit 1 || exit 2
