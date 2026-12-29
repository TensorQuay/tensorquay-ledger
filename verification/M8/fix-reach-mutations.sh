#!/usr/bin/env bash
# A document out of the session's reach is not found (milestone M8, a fix after task 8b-4), tested: each line below
# breaks, on purpose, a promise of it. A command that names a document by its number or by the key of the command that
# made it finds it only when the session may see it: its unit is one the session sees, or the actor made it. Out of
# reach, the lookup answers as for a document that does not exist, word for word, before anything else is checked of
# it. A transfer is also in reach at the unit it goes to, and nowhere else. Every break must make at least one of the
# tests named in run_tests fail. The files are restored after each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the files it changes:
#   verification/M8/fix-reach-mutations.sh
# or only the breaks whose description holds some words:
#   ONLY="transfer" verification/M8/fix-reach-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
[ -f "$root/.dev/local.env" ] && . "$root/.dev/local.env"
K=migrations/0070_reach.sql
# after 8b-4: replaced again in 0071, the journal's commands in reach
L0071=migrations/0071_reach_journal.sql
S=crates/ledger-mod-stock/migrations/0003_reach.sql
X=crates/ledger-mod-sales/migrations/0006_exchange_settings.sql
# task 9b restates these functions: their breaks are made where they are now
PM=crates/ledger-mod-sales/migrations/0010_files.sql
# M8: what a closed shop sold; it restates functions of the files above, and their breaks point there
L0112=migrations/0112_closed_shops_sales.sql
files="$K $S $X migrations/0071_reach_journal.sql $PM $L0112"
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
     || ! scripts/capped cargo test -q -p ledgerd --test reach --no-run >/dev/null 2>&1; then
    echo "NOBUILD"; return
  fi
  scripts/capped cargo test -p ledgerd --test reach --no-fail-fast 2>&1 \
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

breaks 'refund_of_named: the reach check removed' $L0112 \
  '     or not (kernel.in_reach(d)' \
  '     or not (true'
breaks 'sale_document_named: the reach check removed' $K \
  '  if not found or not kernel.in_reach(d) then' \
  '  if not found then'
breaks 'reverse_refund: the reach check removed' $K \
  '  if not found or refund.doc_type <> '\''refund'\'' or not kernel.in_reach(refund) then' \
  '  if not found or refund.doc_type <> '\''refund'\'' then'
breaks 'reverse_payment: the reach check removed' $K \
  '  if not found or payment.doc_type <> '\''payment'\'' or not kernel.in_reach(payment) then' \
  '  if not found or payment.doc_type <> '\''payment'\'' then'
breaks 'the stock lookup: the reach check removed' $S \
  '  if d.id is not null and (kernel.in_reach(d) or mod_stock.goes_to_sight(d)) then' \
  '  if d.id is not null then'
breaks 'out of reach worded differently from not found' $L0112 \
  '      '\''there is no sale or invoice %s: name it by its number or by the key of the command that made it'\'',' \
  '      case when d.id is null then '\''there is no sale or invoice %s: name it by its number or by the key of the command that made it'\'' else '\''you may not see %s'\'' end,'
breaks 'the reach checked after the exchange'\''s window and items' $PM \
  '  sale := kernel.refund_of_named(m ->> '\''of'\'');' \
  '  select * into sale from kernel.document x where x.business_id = foundation.current_business() and x.number = m ->> '\''of'\''; if not found then sale := kernel.refund_of_named(m ->> '\''of'\''); end if;'
breaks 'the actor'\''s own documents not in reach' $L0071 \
  '  select coalesce(foundation.sees_unit(d.org_unit_id) or foundation.sees_own_event(d.business_id, d.created_event_id), false)' \
  '  select coalesce(foundation.sees_unit(d.org_unit_id), false)'
breaks 'the unit'\''s documents not in reach, only the actor'\''s own' $L0071 \
  '  select coalesce(foundation.sees_unit(d.org_unit_id) or foundation.sees_own_event(d.business_id, d.created_event_id), false)' \
  '  select coalesce(foundation.sees_own_event(d.business_id, d.created_event_id), false)'
breaks 'a transfer not in reach where it goes' $S \
  '                    and foundation.sees_unit(a.org_unit_id))' \
  '                    and false)'
breaks 'a transfer in reach at every unit' $S \
  '                    and foundation.sees_unit(a.org_unit_id))' \
  '                    and true)'

if run_tests | grep -qE '^(FAIL |NOBUILD|error: could not compile)'; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks: $caught caught, $missed missed or not run"
[ "$missed" -eq 0 ] && exit 1 || exit 2
