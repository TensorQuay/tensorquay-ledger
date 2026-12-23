#!/usr/bin/env bash
# Breaks for the rule that a break whose code does not build is never caught (M8, BLD-020): scripts/check-break-anchors asks it
# of every break script. Each break must make scripts/tests/tools_test.sh fail. Run from the repository's root:
# verification/M8/nobuild-mutations.sh. Exit 1 = all caught, 2 = some missed, 3 = not restored.
set -u
cd "$(git rev-parse --show-toplevel)"
tool=scripts/check-break-anchors
caught=0; missed=0
restore() { git checkout -q -- "$tool"; }
trap restore EXIT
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
breaks "no script is asked" "$tool" \
  '    if not any(BUILDS.search(line) for line in own):' \
  '    if True:'
breaks "a script without the rule passes" "$tool" \
  '    if not NOT_RUN.search("\n".join(own)):' \
  '    if False:'
breaks "saying it is enough, counting it is not asked" "$tool" \
  'echo "NOT RUN .*missed=\$\(\(missed\+1\)\); return; fi$""", re.M)' \
  'echo "NOT RUN .*return; fi$""", re.M)'
breaks "a failed build may be a failed test" "$tool" \
  '    if any("the build\"" in line for line in own):' \
  '    if False:'
breaks "a build nobody looks at passes" "$tool" \
  '        if "cargo build" in line and not LOOKED.search(line):' \
  '        if False:'
breaks "an install whose release nobody looks at passes" "$tool" \
  '        if INSTALLS.search(function.group(0)) and "cargo build --release" not in function.group(0):' \
  '        if False:'
breaks "a blind last look passes" "$tool" \
  '        if LAST_LOOK.search(line) and UNBUILT not in line:' \
  '        if False:'
if ! git diff --quiet -- "$tool"; then echo "NOT RESTORED: $tool"; exit 3; fi
if scripts/tests/tools_test.sh >/dev/null 2>&1; then echo "restored: the tests pass again on the tool as it is"; else echo "NOT RESTORED: the tests fail on the tool as it is"; exit 3; fi
echo "breaks: $caught caught, $missed missed or not run"
[ "$missed" = 0 ] && exit 1 || exit 2
