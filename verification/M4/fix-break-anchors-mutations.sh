#!/usr/bin/env bash
# The tests of the fix of 30 November (case BLD-012), tested: each line below breaks scripts/check-break-anchors in
# one way, on purpose, and the tool tests are run. Every break must make at least one test fail. The tool is restored
# after each, and at the end.
#
# Run from the root of the repository, with nothing unstaged in the file it changes, and no other break script
# running (the tool tests read every break script, and its files):
#   verification/M4/fix-break-anchors-mutations.sh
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

breaks "a text on two lines is let through" "$tool" \
  '            elif count > 1:' '            elif count > 99:'
breaks "a text that is gone is let through" "$tool" \
  '            if count == 0:' '            if count == -1:'
breaks "a break over three lines is not joined" "$tool" \
  '        if line.endswith("\\"):' '        if False:'
breaks "a file named through a variable is not found" "$tool" \
  '    return VARIABLE.sub(lambda m: variables.get(m.group(1), m.group(0)), word)' '    return word'
breaks "only the first stale break is named" "$tool" \
  '    for line in stale:' '    for line in stale[:1]:'
breaks "the older form reads its file from the wrong place" "$tool" \
  '        file = variables.get("src") if file_at is None else expand(words[file_at], variables)' '        file = words[1] if file_at is None else expand(words[file_at], variables)'
breaks "a stale break does not fail the check" "$tool" \
  '        return 1' '        return 0'
breaks "a dollar escaped inside double quotes keeps its backslash" "$tool" \
  '            if line[i + 1] in "$`":' '            if False:'

if scripts/tests/tools_test.sh >/dev/null 2>&1; then echo "restored: the tests pass again on the tool as it is"; else echo "NOT RESTORED: the tests fail on the tool as it is"; exit 3; fi
echo "breaks caught: $caught; missed: $missed"
[ "$missed" -eq 0 ] || exit 2
exit 1
