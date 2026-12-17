#!/usr/bin/env bash
# The tests of the fix of 6 December (case BLD-016: the check of break anchors follows a view that a later migration
# replaces), tested: each line below breaks scripts/check-break-anchors in one way, on purpose, and the tool tests are
# run. Every break must make at least one test fail. The tool is restored after each, and at the end.
#
# Run from the root of the repository, with nothing unstaged in the file it changes, and no other break script
# running (the tool tests read every break script, and its files):
#   verification/M7/fix-anchors-follow-views-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f .dev/local.env ] && . .dev/local.env
tool=scripts/check-break-anchors
if ! git diff --quiet -- "$tool"; then echo "unstaged changes in the file to be broken: stage or commit it first" >&2; exit 64; fi
restore() { git checkout -q -- "$tool"; }
trap restore EXIT

missed=0; caught=0
breaks() { # description, file, the text as it is, the text broken
  local what="$1" file="$2" from="$3" to="$4" failed
  if [ "$(grep -cF -- "$from" "$file")" != 1 ]; then echo "NOT RUN  $what (the text to break is not there exactly once)"; missed=$((missed+1)); return; fi
  FROM="$from" TO="$to" perl -0pi -e 's/\Q$ENV{FROM}\E/$ENV{TO}/' "$file"
  failed="$(scripts/tests/tools_test.sh 2>&1 | grep -E '^FAIL ' | sed -E 's/^FAIL //; s/ \(.*$//' | sort -u)"
  restore
  if [ -n "$failed" ]; then
    caught=$((caught+1)); echo "CAUGHT   $what: $(printf '%s\n' "$failed" | wc -l) test(s) fail"; printf '%s\n' "$failed" | sed 's/^/           /'
  else
    missed=$((missed+1)); echo "MISSED   $what: no test fails"
  fi
}

breaks "a view is not looked for" "$tool" \
  '        seen = VIEW.search(lines[i])' '        seen = None'
breaks "a line after a view's end is taken as the view's" "$tool" \
  '            if lines[i].rstrip().endswith(";"):' '            if False:'
breaks "a later definition of a view is not counted" "$tool" \
  '        defined += [found.group(1).lower() for found in VIEW.finditer(text)]' '        defined += []'
breaks "anything in a migration counts as replaced" "$tool" \
  '        if name in defined:' '        if True:'

if scripts/tests/tools_test.sh >/dev/null 2>&1; then echo "restored: the tests pass again on the tool as it is"; else echo "NOT RESTORED: the tests fail on the tool as it is"; exit 3; fi
echo "breaks caught: $caught; missed: $missed"
[ "$missed" -eq 0 ] || exit 2
exit 1
