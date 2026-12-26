#!/usr/bin/env bash
# A limit on an amount (milestone M8), tested: each line below breaks, on purpose, a promise of it. It holds for every command
# that moves money, in its own currency only, for who approves too, and it is refused where nothing moves. Every break must
# make at least one of the tests named in run_tests fail. The files are restored after each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the files it changes:
#   verification/M8/limits-shop-mutations.sh
# or only the breaks whose description matches a pattern (grep -E):
#   ONLY="currency" verification/M8/limits-shop-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
[ -f "$root/.dev/local.env" ] && . "$root/.dev/local.env"
K=migrations/0078_money_moved.sql
C=crates/ledger-control/src/lib.rs
G=crates/ledger-gate/src/lib.rs
A=crates/ledger-gate/src/handlers/access.rs
X=crates/ledger-mod-sales/src/lib.rs
T=crates/ledger-mod-stock/src/lib.rs
F=crates/ledger-gate/src/handlers/configuration.rs
files="$F $K $C $G $A $X $T"
for f in $files; do
  if ! git ls-files --error-unmatch -- "$f" >/dev/null 2>&1; then echo "$f is not known to git: stage it first" >&2; exit 64; fi
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
# a break that does not build proves nothing: it is counted as missed (the module's migrations are built into it)
# not `cargo test -q`: it prints no "test <name> ... FAILED" line (found in M5, task 1)
run_tests() {
  if ! scripts/capped cargo build -q -p ledgerd -p tql >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p ledgerd --test shop_from_nothing --no-run >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p ledger-gate --test limits --no-run >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p ledger-control --lib --no-run >/dev/null 2>&1; then
    echo "NOBUILD"; return
  fi
  { scripts/capped cargo test -p ledgerd --test shop_from_nothing --no-fail-fast
    scripts/capped cargo test -p ledger-gate --test limits --no-fail-fast
    scripts/capped cargo test -p ledger-control --lib --no-fail-fast; } 2>&1 \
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

breaks 'a limit is kept on journals only' $G \
  '            ledger_control::keep_money(&permit.limited, &moved)?;' \
  ''
breaks 'another currency passes a limit' $C \
  '    if amount > 0 && (of != currency || amount > most) {' \
  '    if amount > 0 && of == currency && amount > most {'
breaks 'the limit itself is over' $C \
  '    if amount > 0 && (of != currency || amount > most) {' \
  '    if amount > 0 && (of != currency || amount >= most) {'
breaks 'an approver'\''s limit is not kept' $G \
  '            _ => ledger_control::keep_money(&permit.limited, &moves),' \
  '            _ => Ok(()),'
breaks 'a request does not keep what it would move' $K \
  '   where p.business_id = foundation.current_business() and p.number = $1 and p.status = '\''pending'\'' and p.moves is null' \
  '   where false'
breaks 'a limit where nothing moves is taken' $A \
  '    if moving.is_empty() && known {' \
  '    if false {'
breaks 'the reply does not say for which commands' $A \
  '            if let Some(holds_for) = holds_for {' \
  '            if let Some(holds_for) = holds_for.filter(|_| false) {'
breaks 'goods come in at no amount' $T \
  '            "stock.receive" | "stock.open" | "stock.adjust" | "stockcount.post" => Moves::Written,' \
  '            "stock.open" | "stock.adjust" | "stockcount.post" => Moves::Written,'
breaks 'what is written is counted on both sides' $K \
  '                            where e.business_id = b and e.event_id = kernel.current_event_id() and l.amount_minor > 0' \
  '                            where e.business_id = b and e.event_id = kernel.current_event_id() and l.amount_minor <> 0'
breaks 'a rule'\''s bound holds for journals only' $G \
  '            judged_lines.extend(moved.as_array().cloned().unwrap_or_default());' \
  '            let _ = &mut judged_lines;'
breaks 'a rule'\''s bound where nothing moves is taken' $F \
  '    if known && bound_holds_for(&given, catalogue).is_some_and(|on| on.is_empty()) {' \
  '    if false && known {'
breaks 'a rule does not say for which commands' $F \
  '    bound_holds_for(inputs, catalogue).map(|on| ("amount_bound_on", json!(on)))' \
  '    bound_holds_for(inputs, catalogue).filter(|_| false).map(|on| ("amount_bound_on", json!(on)))'

if run_tests | grep -qE '^(FAIL |NOBUILD|error: could not compile)'; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks: $caught caught, $missed missed or not run"
[ $((caught+missed)) -gt 0 ] || { echo "no break matches: nothing is proved"; exit 2; }
[ "$missed" -eq 0 ] && exit 1 || exit 2
