#!/usr/bin/env bash
# Breaks for fix-anchors-every-place (M8): scripts/check-break-anchors reads every place a break changes, as its
# script's own breaks() names them. Each break must make scripts/tests/tools_test.sh fail. Run from the repository's
# root: verification/M8/fix-anchors-every-place-mutations.sh. Exit 1 = all caught, 2 = some missed, 3 = not restored.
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
breaks "only a break's first text is read" "$tool" \
  '        for at in texts:' '        for at in texts[:1]:'
breaks "every other argument read as a text, the tests too" "$tool" \
  'TEXT = re.compile(r"^from\d*$")' 'TEXT = re.compile(r"^(from\d*|tests)$")'
breaks "the file's position not read from the script" "$tool" \
  '    file_at = names.get("src", names.get("file"))' '    file_at = 2 if names else None'
if ! git diff --quiet -- "$tool"; then echo "NOT RESTORED: $tool"; exit 3; fi
echo "breaks: $caught caught, $missed missed or not run"
[ "$missed" = 0 ] && exit 1 || exit 2
