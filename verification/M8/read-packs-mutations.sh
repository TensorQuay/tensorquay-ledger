#!/usr/bin/env bash
# Breaks for the look at the break scripts (M8, BLD-031): a break on a pack changes a version that its tests read. Each must make
# scripts/tests/read_packs_test.sh fail. Run from the repository's root:
#   verification/M8/read-packs-mutations.sh
# Exit 1 = all caught, 2 = some missed, 3 = not restored. It builds nothing.
set -u
cd "$(git rev-parse --show-toplevel)"
A=scripts/check-break-anchors
files="$A"
for f in $files; do
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
caught=0; missed=0
restore() { git checkout -q -- $files; }
trap restore EXIT
breaks() { # description, file, the text as it is, the text broken
  local what="$1" file="$2" from="$3" to="$4" failed
  # ONLY=<words>: run only the breaks whose description holds them
  if [ -n "${ONLY-}" ] && [[ "$what" != *"$ONLY"* ]]; then return; fi
  if [ "$(grep -cF -- "$from" "$file")" != 1 ]; then echo "NOT RUN  $what (the text to break is not there exactly once)"; missed=$((missed+1)); return; fi
  FROM="$from" TO="$to" perl -0pi -e 's/\Q$ENV{FROM}\E/$ENV{TO}/' "$file"
  failed="$(scripts/tests/read_packs_test.sh 2>&1 | grep -E '^FAIL ' | sed -E 's/^FAIL //; s/ \(.*$//' | sort -u)"
  restore
  if [ -n "$failed" ]; then
    caught=$((caught+1)); echo "CAUGHT   $what: $(printf '%s\n' "$failed" | wc -l) test(s) fail"; printf '%s\n' "$failed" | sed 's/^/           /'
  else
    missed=$((missed+1)); echo "MISSED   $what: no test fails"
  fi
}
breaks 'a list that breaks an old version goes by' $A \
  'if named and min(named) > mine else []' \
  'if False else []'
breaks 'a list on an older version that is read too is refused' $A \
  'if named and min(named) > mine else []' \
  'if named and max(named) > mine else []'
breaks 'a list on a newer version is refused' $A \
  'if named and min(named) > mine else []' \
  'if named and mine not in named else []'
breaks 'version 1.10 counts as older than 1.5' $A \
  'if named and min(named) > mine else []' \
  'if named and min(f"{a}.{b}" for a, b in named) > f"{mine[0]}.{mine[1]}" else []'
breaks 'a pack whose name only ends alike counts' $A \
  'rf"(?<![\w-]){re.escape(pack.group(1))}' \
  'rf"{re.escape(pack.group(1))}'
breaks 'only the first program of a list is looked at' $A \
  'for program in set(re.findall(r"--test[ =]([a-z][a-z0-9_]*)", text)):' \
  'for program in re.findall(r"--test[ =]([a-z][a-z0-9_]*)", text)[:1]:'
breaks 'a version in a constant goes by' $A \
  "rf'\\bconst {constant}: &str" \
  "rf'\\bconst X{constant}: &str"
breaks 'a list of the walk goes by' $A \
  '    if re.search(r"^[^#\n]*scripts/end-to-end\b", text, re.M):' \
  '    if False:'
breaks 'the walk is taken to read the oldest' $A \
  '        named.add(max(' \
  '        named.add(min('
if scripts/tests/read_packs_test.sh >/dev/null 2>&1; then echo "restored: the tests pass again on the tool as it is"; else echo "NOT RESTORED: the tests fail on the tool as it is"; exit 3; fi
echo "breaks: $caught caught, $missed missed or not run"
[ "$missed" = 0 ] && exit 1 || exit 2
