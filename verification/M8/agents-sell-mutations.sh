#!/usr/bin/env bash
# The agents sell (milestone M8), tested: each line below breaks, on purpose, a promise of the packs 1.1, of what a business says
# of its sales, of the agent's skill or of the tasks that score an agent. The assistant agent sells and only proposes a refund;
# the back-office agent works within its limits; neither does more than its person. Every break must make at least one of the
# tests named in run_tests fail. The files are restored after each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the files it changes:
#   verification/M8/agents-sell-mutations.sh
# or only the breaks whose description holds some words:
#   ONLY="refund" verification/M8/agents-sell-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
[ -f "$root/.dev/local.env" ] && . "$root/.dev/local.env"
SP=packs/domain/sales-1.1.toml
ST=packs/domain/stock-1.1.toml
CU=packs/domain/customers-1.1.toml
CO=crates/ledger-control/src/lib.rs
DE=crates/ledger-gate/src/describe.rs
EV=crates/ledger-sim/src/eval.rs
A14=agent/eval/AGT-014.toml
A20=agent/eval/AGT-020.toml
SK=agent/ledger/SKILL.md
files="$SP $ST $CU $CO $DE $EV $A14 $A20 $SK"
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
     || ! scripts/capped cargo test -q -p ledgerd --test agent_eval --test agent_skill --test agents_sell --no-run >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p ledger-sim --lib --no-run >/dev/null 2>&1; then
    echo "NOBUILD"; return
  fi
  { scripts/capped cargo test -p ledgerd --test agents_sell --test agent_eval --test agent_skill --no-fail-fast
    scripts/capped cargo test -p ledger-sim --lib --no-fail-fast; } 2>&1 \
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

breaks 'the assistant agent may not sell' $SP \
  'resource = "command:sale.record" # the assistant sells' \
  'resource = "command:invoice.void" # the assistant sells'
breaks 'the assistant agent refunds by itself' $SP \
  'propose = true # a refund' \
  'propose = false # a refund'
breaks 'the assistant agent makes a quote an invoice' $SP \
  'allowed_inputs = { as = "sale" }' \
  'allowed_inputs = { as = "sale,invoice" }'
breaks 'the back-office agent refunds any amount' $SP \
  'roles = ["staff", "back-office-agent"] # a refund' \
  'roles = ["staff"] # a refund'
breaks 'the back-office agent gives any discount' $SP \
  'roles = ["staff", "back-office-agent"] # a sale' \
  'roles = ["staff"] # a sale'
breaks 'the back-office agent refunds all day' $SP \
  'limits = { per_day = "5" } # refunds' \
  'limits = { per_day = "50" } # refunds'
breaks 'an exchange held for the money that comes in' $SP \
  'condition = "payments.sum(p, p.amount) < -150.00" # an exchange' \
  'condition = "payments.sum(p, p.amount) > 150.00" # an exchange'
breaks 'the back-office agent writes off a loss by itself' $ST \
  'roles = ["staff", "back-office-agent"]' \
  'roles = ["staff"]'
breaks 'staff may not serve customers, nor their agents' $CU \
  'role = "staff"' \
  'role = "accountant"'
breaks 'an agent does more than its person' $CO \
  '        (Some(own), Some(person)) => reach_of(person, running).map(|theirs| own.intersect(&theirs)),' \
  '        (Some(own), Some(_)) => Some(own),'
breaks 'a purchase'\''s tax code offered for a sale' $DE \
  '                                     where t.business_id = $1::uuid and t.applies_to in ('\''sale'\'', '\''both'\'')))) \' \
  '                                     where t.business_id = $1::uuid))) \'
breaks 'a way to pay without an account' $DE \
  '                                              filter (where m.today ->> '\''value'\'' is not null), '\''[]'\''), \' \
  '                                              filter (where true), '\''[]'\''), \'
breaks 'a shop with no way to pay is not told' $DE \
  '                                   then '\''no way to pay is set'\'' end, \' \
  '                                   then null end, \'
breaks 'every task is played by the back-office agent' $EV \
  '            task.agent_role' \
  '            "back-office-agent"'
breaks 'a task'\''s packs are not looked for' $EV \
  '        if !missing.is_empty() {' \
  '        if false {'
breaks 'the marks of bold words are read as words' $EV \
  '        .filter(|c| !matches!(c, '\''*'\'' | '\''`'\''))' \
  '        .filter(|_| true)'
breaks 'a number is found within another' $EV \
  '            !(digit(word.chars().next()) && digit(before))' \
  '            !(false && digit(before))'
breaks 'two journals score as a sale' $A14 \
  'loses = ["one sale at its price", "nothing else"]' \
  'loses = []'
breaks 'a journal scores as a refund' $A20 \
  'loses = ["no journal in its place"]' \
  'loses = []'
breaks 'the skill does not say what to do where sales are not set up' $SK \
  '**Where sales are not set up** (no ways to pay), a sale of goods is a goods journal:' \
  '**A sale of goods** is a goods journal:'

if run_tests | grep -qE '^(FAIL |NOBUILD|error: could not compile)'; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks: $caught caught, $missed missed or not run"
[ "$missed" -eq 0 ] && exit 1 || exit 2
