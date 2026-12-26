#!/usr/bin/env bash
# A request as the person who decides on it reads it (milestone M8), tested: each line below breaks, on purpose, a promise of
# it. Money is said as money in its currency's own places and never guessed at, a moment by the shop's clock, a code with its
# name; what was sent stands beside it. On the page, and in tql's table. Every break must make at least one of the tests named
# in run_tests fail. The files are restored after each. (A shop back from its backup: scripts/tests/install_from_backup_test.sh.)
#
# Run from the root of the repository, with the development database up and nothing unstaged in the files it changes:
#   verification/M8/fix-e2e-3-mutations.sh
# or only the breaks whose description holds some words:
#   ONLY="currency" verification/M8/fix-e2e-3-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
[ -f "$root/.dev/local.env" ] && . "$root/.dev/local.env"
S=crates/ledger-gate/src/said.rs
C=crates/ledger-control/src/currencies.rs
R=crates/ledger-control/src/rules.rs
P=crates/ledgerd/src/page.rs
T=crates/tql/src/main.rs
I=crates/ledgerd/src/init.rs
files="$S $C $R $P $T $I"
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
     || ! scripts/capped cargo test -q -p ledgerd --test approval_page --test init --no-run >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p ledger-control --lib --no-run >/dev/null 2>&1; then
    echo "NOBUILD"; return
  fi
  { scripts/capped cargo test -p ledgerd --test approval_page --test init --no-fail-fast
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

breaks 'after a theft only the owner'\''s keys end' $I \
  '          where (a.code = '\''owner'\'' or $2) and c.revoked_at is null \' \
  '          where (a.code = '\''owner'\'' or ($2 and false)) and c.revoked_at is null \'
breaks 'a link waiting still enrols after a theft' $I \
  '        end_every_enrolment(pool, &gate, key).await?;' \
  '        let _ = (&gate, end_every_enrolment);'
breaks 'a currency nobody knows is guessed at' $C \
  '    if !known {' \
  '    if false {'
breaks 'no commas in a large amount' $C \
  '        if n > 0 && (whole.len() - n) % 3 == 0 {' \
  '        if false {'
breaks 'a time in Greenwich' $S \
  '                               else to_char(t.at::timestamptz at time zone b.time_zone, '\''FMDD FMMonth YYYY, HH24:MI'\'') end), '\''{}'\'') \' \
  '                               else to_char(t.at::timestamptz at time zone '\''UTC'\'', '\''FMDD FMMonth YYYY, HH24:MI'\'') end), '\''{}'\'') \'
breaks 'the page shows cents only' $P \
  '    if let Some(words) = said["$said"].as_str() {' \
  '    if let Some(words) = said["$none"].as_str() {'
breaks 'the names of accounts are not said' $P \
  '    if let Some(name) = said["$name"].as_str() {' \
  '    if let Some(name) = said["$none"].as_str() {'
breaks 'tql'\''s table shows cents only' $T \
  '        (Some(words), _) => format!("{words} ({})", cell(value)),' \
  '        (Some(_), _) => cell(value),'
breaks 'a rule'\''s bound has two places in every currency' $R \
  '        |units| crate::currencies::written(units, currency),' \
  '        |units| crate::currencies::written(units, "SGD"),'

if run_tests | grep -qE '^(FAIL |NOBUILD|error: could not compile)'; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks: $caught caught, $missed missed or not run"
[ "$missed" -eq 0 ] && exit 1 || exit 2
