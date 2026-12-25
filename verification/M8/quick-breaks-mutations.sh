#!/usr/bin/env bash
# Breaks for the run of breaks caught before (M8, BLD-027): scripts/break-again, and what scripts/capped does for it. Each
# must make scripts/tests/break_again_test.sh fail. Run from the repository's root:
#   verification/M8/quick-breaks-mutations.sh
# Exit 1 = all caught, 2 = some missed, 3 = not restored. It builds nothing.
set -u
cd "$(git rev-parse --show-toplevel)"
A=scripts/break-again
C=scripts/capped
files="$A $C"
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
  failed="$(scripts/tests/break_again_test.sh 2>&1 | grep -E '^FAIL ' | sed -E 's/^FAIL //; s/ \(.*$//' | sort -u)"
  restore
  if [ -n "$failed" ]; then
    caught=$((caught+1)); echo "CAUGHT   $what: $(printf '%s\n' "$failed" | wc -l) test(s) fail"; printf '%s\n' "$failed" | sed 's/^/           /'
  else
    missed=$((missed+1)); echo "MISSED   $what: no test fails"
  fi
}
breaks "a break its few tests don't see is missed at once" $A \
  '            asked = {what: [] for what, names in asked.items() if names and what not in last_time}' \
  '            asked = {}'
breaks "the oldest record is asked" $A \
  '                if newest.get(what, ("",))[0] <= when:' \
  '                if newest.get(what, ("9",))[0] >= when:'
breaks "a break of an early script isn't known again" $A \
  '            of = [what for what in breaks if rest == what or rest.startswith((what + ":", what + " ("))]' \
  '            of = [what for what in breaks if rest.startswith(what + ": ")]'
breaks "the early records are left aside" $A \
  '        if ran and script not in ran.group(1):' \
  '        if not ran or script not in ran.group(1):'
breaks "a test that is there no more is asked" $A \
  '    there = [name for name in names if re.fullmatch(r"[\w:]+", name) and name.split("::")[-1] in crates]' \
  '    return names[:MOST]'
breaks "no record is asked" $A \
  'MOST = 3' \
  'MOST = 0'
breaks "a missed break ends as if all were caught" $A \
  '    return 2 if missed else 1' \
  '    return 1'
breaks "tests that fail on the sources as they are go unsaid" $A \
  '            if run.child.returncode not in (1, 2):' \
  '            if False:'
breaks "words that no break holds run nothing and say nothing" $A \
  '    if not chosen:' \
  '    if False:'
breaks "the last look asks every test" $A \
  'else export LEDGER_TESTS="$again_names"; fi' \
  'else export LEDGER_TESTS=""; fi'
breaks "stopped twice, the script is hit while it puts its file back" $A \
  '        if self.child and self.child.poll() is None and not self.told:' \
  '        if self.child and self.child.poll() is None:'
breaks "two breaks of the same words pass for each other" $A \
  '    if twice:' \
  '    if False:'
breaks "a break the reading didn't find goes unsaid" $A \
  '|| echo "NOT LISTED $1"; return 0; fi' \
  '|| true; return 0; fi'
breaks "one not found is no reason to fail" $A \
  ' if what not in last_time | whole] + sorted(unlisted)' \
  ' if what not in last_time | whole]'
breaks "stopped, it doesn't wait for the sources" $A \
  '            os.killpg(self.child.pid, signal.SIGTERM)' \
  '            os._exit(143)'
breaks "a build gets the names too" $C \
  '[ "${1##*/}" = cargo ] && [ "${2:-}" = test ]' \
  '[ "${1##*/}" = cargo ]'
breaks "every test is run all the same" $C \
  '  set -- "$@" "${names[@]}"' \
  '  :'
if scripts/tests/break_again_test.sh >/dev/null 2>&1; then echo "restored: the tests pass again on the tool as it is"; else echo "NOT RESTORED: the tests fail on the tool as it is"; exit 3; fi
echo "breaks: $caught caught, $missed missed or not run"
[ "$missed" = 0 ] && exit 1 || exit 2
