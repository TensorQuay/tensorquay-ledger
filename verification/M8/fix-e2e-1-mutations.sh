#!/usr/bin/env bash
# What the first end-to-end run over all phases found (milestone M8), tested: each line below breaks, on purpose, a
# promise of the fix. A follow-up rule runs once in a chain, whatever leads back to it; every read takes every input it
# names; a command says that it needs a reason; a profile is read for who may apply it. Every break must make at least
# one of the tests named in run_tests fail. The files are restored after each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the files it changes:
#   verification/M8/fix-e2e-1-mutations.sh
# or only the breaks whose description holds some words:
#   ONLY="chain" verification/M8/fix-e2e-1-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
[ -f "$root/.dev/local.env" ] && . "$root/.dev/local.env"
K=migrations/0073_follow_up_chain.sql
G=crates/ledger-gate/src/lib.rs
C=crates/ledger-gate/src/handlers/configuration.rs
Y=crates/ledger-gate/src/handlers/privacy.rs
I=crates/ledger-gate/src/imports.rs
V=crates/ledgerd/src/serve.rs
F=crates/ledger-services/src/profiles.rs
T=crates/tql/src/main.rs
files="$K $G $C $Y $I $V $F $T"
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
     || ! scripts/capped cargo test -q -p ledger-gate --test follow_ups --test recheck --no-run >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p ledgerd --test contract_by_tql --test follow_ups --no-run >/dev/null 2>&1; then
    echo "NOBUILD"; return
  fi
  { scripts/capped cargo test -p ledger-gate --test follow_ups --test recheck --no-fail-fast
    scripts/capped cargo test -p ledgerd --test contract_by_tql --test follow_ups --no-fail-fast; } 2>&1 \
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

breaks 'a rule is asked again in its own chain' $K \
  '  if d ->> '\''rule'\'' = any (so_far) then' \
  '  if false then'
breaks 'the chain is not handed on' $K \
  'filled, key, so_far || (d ->> '\''rule'\''));' \
  'filled, key, array[d ->> '\''rule'\'']);'
breaks 'a recheck begins a new chain' $K \
  '          control.follow_up_chain() || '\''calculation.recheck'\''::text)' \
  '          array['\''calculation.recheck'\''])'
breaks 'the closing of a refused follow-up begins a new chain' $K \
  '  perform pg_catalog.set_config('\''ledger.follow_up'\'', f.key, true);' \
  '  perform pg_catalog.set_config('\''ledger.follow_up'\'', '\'''\'', true);'
breaks 'a follow-up of before has no chain' $K \
  '  select coalesce((select case when f.chain = '\''{}'\'' then array[f.rule_code] else f.chain end' \
  '  select coalesce((select f.chain'
breaks 'the gate does not name the follow-up it runs' $G \
  '            .bind(follow_up.then_some(key))' \
  '            .bind(None::<&str>)'
breaks 'an approved follow-up belongs to no chain' $K \
  '   where p.business_id = foundation.current_business() and p.number = $1 and f.status = '\''held'\''' \
  '   where p.business_id = foundation.current_business() and p.number = $1 and f.status = '\''waiting'\'''
breaks 'a held follow-up is not marked as held' $K \
  '   where f.business_id = foundation.current_business() and f.key = $1 and f.status = '\''waiting'\''' \
  '   where f.business_id = foundation.current_business() and f.key = $1 and false'
breaks 'a held follow-up stays held when its request ends' $K \
  '  if old.status = '\''pending'\'' and new.status <> '\''pending'\'' then' \
  '  if false then'
breaks 'nobody is warned of a rule on its own follow-up' $C \
  '    ledger_control::rules::applies_to(applies, follows, group).then(|| {' \
  '    (false && ledger_control::rules::applies_to(applies, follows, group)).then(|| {'
breaks 'named texts stay text in a query' $V \
  '        InputKind::Pairs => written(&text).unwrap_or_else(|| {' \
  '        InputKind::Pairs => written("").unwrap_or_else(|| {'
breaks 'describe is silent about the reason' $Y \
  '        true' \
  '        false'
breaks 'the example leaves the reason out' $G \
  '    if needs_reason {' \
  '    if false {'
breaks 'a profile is read before anyone is asked' $G \
  '        self.authorize(principal, name, inputs).await.map(|_| ())' \
  '        self.authorize(principal, name, inputs).await.ok(); Ok(())'

if run_tests | grep -qE '^(FAIL |NOBUILD|error: could not compile)'; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks: $caught caught, $missed missed or not run"
[ "$missed" -eq 0 ] && exit 1 || exit 2
