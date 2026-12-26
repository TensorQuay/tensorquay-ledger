#!/usr/bin/env bash
# A press on the approval page is what was meant, and what it shows is true when it is pressed (milestone M8), tested: each line below
# breaks, on purpose, a promise of it. Every break must make at least one of the tests named in run_tests fail. The files are restored
# after each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the files it changes:
#   verification/M8/page-enter-mutations.sh
# or only the breaks whose description holds some words:
#   ONLY="reason" verification/M8/page-enter-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
[ -f "$root/.dev/local.env" ] && . "$root/.dev/local.env"
P=crates/ledgerd/src/page.rs
G=crates/ledger-gate/src/lib.rs
S=crates/ledger-gate/src/said.rs
files="$P $G $S"
for f in $files; do
  if ! git ls-files --error-unmatch -- "$f" >/dev/null 2>&1; then echo "$f is not known to git: stage it first" >&2; exit 64; fi
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
# a break that does not build proves nothing: it is counted as missed (the module's migrations are built into it)
# not `cargo test -q`: it prints no "test <name> ... FAILED" line (found in M5, task 1)
run_tests() {
  if ! scripts/capped cargo build -q -p ledgerd -p tql >/dev/null 2>&1 || ! scripts/capped cargo test -q -p ledger-gate --lib --no-run >/dev/null 2>&1 \
    || ! scripts/capped cargo test -q -p ledgerd --bin ledgerd --test approval_page --no-run >/dev/null 2>&1; then
    echo "NOBUILD"; return
  fi
  { scripts/capped cargo test -p ledger-gate --lib --no-fail-fast said::
    scripts/capped cargo test -p ledgerd --bin ledgerd --no-fail-fast page::
    scripts/capped cargo test -p ledgerd --test approval_page --no-fail-fast; } 2>&1 \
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

breaks 'Enter in the reason presses Approve' $P \
  '<button type=\"submit\" disabled hidden></button><input type' \
  '<input type'
breaks 'an approval with a reason goes through' $G \
  '        if approve && reason.is_some_and(|written| !written.trim().is_empty()) {' \
  '        if approve && reason.is_none() {'
breaks 'blanks pass for a reason' $G \
  '        if approve && reason.is_some_and(|written| !written.trim().is_empty()) {' \
  '        if approve && reason.is_some_and(|written| !written.is_empty()) {'
breaks 'the reason is gone from the field' $P \
  '            shown["reason_written"] = Value::from(written);' \
  '            shown["reason_written"] = Value::from(written.map(|_| ""));'
breaks 'only who could decide it then is named' $G \
  '                for noted in self.approvers_now(number, &shown["rules"]).await? {' \
  '                for noted in shown["approvers"].as_array().cloned().unwrap_or_default() {'
breaks 'a figure of another day passes for today' $S \
  '    earlier' \
  '    false'
breaks 'a refund of what is left passes for a fixed sum' $S \
  '        || (command == "refund.record" && inputs["lines"].is_null())' \
  '        || (command == "refund.record" && !inputs["lines"].is_null())'
breaks 'the page keeps when the sum is from' $P \
  '        let then = if request["glance_then"] == true {' \
  '        let then = if request["glance_then"] == 1 {'
breaks 'a line at 0.00 is not named' $S \
  '        .filter(|(_, (value, _))| *value == 0)' \
  '        .filter(|(_, (value, _))| *value < 0)'
breaks 'what is given for nothing is not on the page' $P \
  '    if let Some(lines) = request["for_nothing"].as_str() {' \
  '    if let Some(lines) = request["nothing"].as_str() {'

[ "$matched" -gt 0 ] || { echo "no break holds ONLY=$ONLY" >&2; exit 64; }
if run_tests | grep -qE '^(FAIL |NOBUILD|error: could not compile)'; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks: $caught caught, $missed missed or not run"
[ "$missed" -eq 0 ] && exit 1 || exit 2
