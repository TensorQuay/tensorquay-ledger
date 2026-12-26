#!/usr/bin/env bash
# A held request keeps the day it was asked (milestone M8), tested: each line below breaks, on purpose, a promise of it.
# What is approved later stands on the day it was asked, where its command takes a day and named none; a change of a
# record holds from its approval; the days it waited hold it no second time; the page and the answers say the day. Every
# break must make at least one of the tests named in run_tests fail. The files are restored after each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the files it changes:
#   verification/M8/asked-day-mutations.sh
# or only the breaks whose description holds some words:
#   ONLY="the page" verification/M8/asked-day-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
[ -f "$root/.dev/local.env" ] && . "$root/.dev/local.env"
G=crates/ledger-gate/src/lib.rs
P=crates/ledgerd/src/page.rs
W=crates/ledger-gate/src/waiting.rs
files="$G $P $W"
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
     || ! scripts/capped cargo build -q -p ledger-sim >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p ledgerd --bin ledgerd --test agents_sell --test approval_page --test dated_commands --no-run >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p ledger-control -p ledger-sim --lib --no-run >/dev/null 2>&1; then
    echo "NOBUILD"; return
  fi
  { scripts/capped cargo test -p ledgerd --bin ledgerd page::
    scripts/capped cargo test -p ledgerd --test agents_sell --test approval_page --test dated_commands --no-fail-fast
    scripts/capped cargo test -p ledger-control -p ledger-sim --lib --no-fail-fast; } 2>&1 \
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

breaks 'the day it was asked is not kept' $G \
  '    if !named && takes_one {' \
  '    if false {'
breaks 'the day the command named is written over' $G \
  '    if !named && takes_one {' \
  '    if takes_one {'
breaks 'a change of a record is kept to the day it was asked' $G \
  '    let takes_one = handler.dates() == Some(handlers::Dates::Entry);' \
  '    let takes_one = handler.dates().is_some();'
breaks 'the days it waited make a back-dated sale of it' $G \
  '                approval.map(|approval| approval.asked.day.as_str()),' \
  '                approval.and_then(|_| None),'
breaks 'nobody is told that it stands on another day than it was asked' $G \
  '            && approval.asked.ago != 0' \
  '            && approval.asked.ago == i64::MAX'
breaks 'who asked is not told the day' $G \
  '                    held = held.with_fact("recorded_for", day);' \
  '                    let _ = day;'
breaks 'the page does not say that it was asked earlier' $G \
  '                None if asked.on.ago != 0 && !asked.keeps => {' \
  '                None if false && !asked.keeps => {'
breaks 'the event does not say whose word the day is' $G \
  'approval.filter(|approval| approval.given)' \
  'approval.filter(|_| false)'
breaks 'the request does not say the day it will stand on' $G \
  '            if asked.given {' \
  '            if false {'

breaks 'the list keeps silent on the day it will stand on' $W \
  '|asked| asked.inputs),' \
  '|_| one.asked["inputs"].clone()),'
breaks 'the page keeps to itself that it was asked earlier' $P \
  '    if let Some(asked) = request["asked"].as_str() {' \
  '    if let Some(asked) = request["no-day"].as_str() {'

[ "$matched" -gt 0 ] || { echo "no break holds ONLY=$ONLY" >&2; exit 64; }
if run_tests | grep -qE '^(FAIL |NOBUILD|error: could not compile)'; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks: $caught caught, $missed missed or not run"
[ "$missed" -eq 0 ] && exit 1 || exit 2
