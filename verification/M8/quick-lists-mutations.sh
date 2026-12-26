#!/usr/bin/env bash
# A break script builds the test programs it runs, no others (case BLD-029, milestone M8), tested: each line below breaks that rule of
# scripts/check-break-anchors, on purpose. Every break must make at least one check of scripts/tests/tools_test.sh fail. The file is
# restored after each. It builds nothing.
#
# Run from the root of the repository, with nothing unstaged in scripts/check-break-anchors:
#   verification/M8/quick-lists-mutations.sh
# It exits 1 when every break was caught (the checks failed, as they must), and 2 when a break went unnoticed.
set -u
cd "$(git rev-parse --show-toplevel)" || exit 3
A=scripts/check-break-anchors
git diff --quiet -- $A || { echo "stage or commit $A first"; exit 3; }
restore() { git checkout -q -- $A; }
trap restore EXIT
caught=0; missed=0
run_tests() { scripts/tests/tools_test.sh 2>&1 | grep -E '^FAIL'; }
breaks() { # description, file, the text as it is, the text broken
  local what="$1" src="$2" from="$3" to="$4" failed
  if [ "$(grep -cF -- "$from" "$src")" != 1 ]; then echo "NOT RUN  $what (the text to break is not there exactly once)"; missed=$((missed+1)); return; fi
  FROM="$from" TO="$to" perl -0pi -e 's/\Q$ENV{FROM}\E/$ENV{TO}/' "$src"
  failed="$(run_tests | grep '^FAIL.*BLD-029')"
  restore
  if [ -n "$failed" ]; then caught=$((caught+1)); echo "CAUGHT   $what"; printf '%s\n' "$failed" | sed 's/^/           /'
  else missed=$((missed+1)); echo "MISSED   $what: no check fails"; fi
}

breaks "nobody asks what a script builds" $A \
  'for fault in unbuilt(script) + too_much(script, root))' 'for fault in unbuilt(script))'
breaks "a build of every test program is taken" $A \
  '                wide = {"--tests", "--all-targets"} & set(words)' '                wide = {"--all-targets"} & set(words)'
breaks "a run of whole crates is taken" $A \
  'MANY = 5' 'MANY = 500'
breaks "words after two dashes count as names" $A \
  '                named = {"--test", "--lib", "--bin", "--doc"} & set(words) or "$" in rest' '                named = " -- " in rest or {"--test", "--lib", "--bin", "--doc"} & set(words) or "$" in rest'
breaks "a script that names its programs is refused" $A \
  '                wide = not named and (' '                wide = ('

if run_tests | grep -q '^FAIL'; then echo "NOT RESTORED: the checks fail on the file as it is"; exit 3; fi
echo "restored: the checks pass again on the file as it is"
echo "breaks: $caught caught, $missed missed or not run"
[ "$missed" -eq 0 ] && exit 1 || exit 2
