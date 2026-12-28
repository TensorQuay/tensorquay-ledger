#!/usr/bin/env bash
# Breaks for the look at the packs (M8, BLD-030): a pack's file that is in main never changes. Each must make
# scripts/tests/packs_test.sh fail. Run from the repository's root:
#   verification/M8/pack-files-mutations.sh
# Exit 1 = all caught, 2 = some missed, 3 = not restored. It builds nothing.
set -u
cd "$(git rev-parse --show-toplevel)"
P=scripts/check-packs
files="$P"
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
  failed="$(scripts/tests/packs_test.sh 2>&1 | grep -E '^FAIL ' | sed -E 's/^FAIL //; s/ \(.*$//' | sort -u)"
  restore
  if [ -n "$failed" ]; then
    caught=$((caught+1)); echo "CAUGHT   $what: $(printf '%s\n' "$failed" | wc -l) test(s) fail"; printf '%s\n' "$failed" | sed 's/^/           /'
  else
    missed=$((missed+1)); echo "MISSED   $what: no test fails"
  fi
}
breaks 'a pack that changed goes by' $P \
  'elif ! git show "$base:$file" | cmp -s - "$file"; then' \
  'elif false; then'
breaks 'a pack that is gone goes by' $P \
  '  if [ ! -f "$file" ]; then' \
  '  if [ ! -f "$file" ]; then continue; elif false; then'
breaks 'the packs for tests may not change either' $P \
  'packs/reference/*) continue ;;' \
  'packs/reference/nothing/*) continue ;;'
breaks 'an old main counts as well as the newest' $P \
  'if [ -z "$nearest" ] || [ "$away" -lt "$nearest" ]; then' \
  'if [ -z "$nearest" ] || [ "$away" -gt "$nearest" ]; then'
breaks 'where no main is known nothing is said' $P \
  'fetch main, with its history" >&2; exit 64; }' \
  'fetch main, with its history" >\&2; exit 0; }'
breaks 'what is committed on the branch counts as main'"'"'s' $P \
  'shared="$(git merge-base HEAD "$ref" 2>/dev/null)" || continue' \
  'shared="$(git rev-parse HEAD)"'
if scripts/tests/packs_test.sh >/dev/null 2>&1; then echo "restored: the tests pass again on the tool as it is"; else echo "NOT RESTORED: the tests fail on the tool as it is"; exit 3; fi
echo "breaks: $caught caught, $missed missed or not run"
[ "$missed" = 0 ] && exit 1 || exit 2
