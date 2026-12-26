#!/usr/bin/env bash
# The tests of M7's task 5d, tested: each line below breaks, on purpose, a promise of a posting that says when it
# takes effect (KER-033, KER-034, RPT-002 month by month). Then the simulator's tests, the gate's dated postings and the
# office's year through ledgerd and tql are run. Every break must make at least one of them fail. The files are
# restored after each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the files it changes:
#   verification/M7/T5d-dated-postings-mutations.sh
# or only the breaks whose description matches a pattern (grep -E), the others said to be NOT ASKED:
#   ONLY="whatever day it is given" verification/M7/T5d-dated-postings-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
K=migrations/0044_dated_postings.sql
A=crates/ledger-sim/src/answer.rs
W=crates/ledger-sim/src/world.rs
P=crates/ledger-sim/src/replay.rs
# M8 task 2b: kernel.write_entry, post_entry, append_event, reverse_event and reconcile are replaced by 0059
L0059=migrations/0059_valuation.sql
# M8 task 5b: reverse_event's reversal step is kernel.reverse_entries in 0065, and reverse_event is replaced there
L0065=migrations/0065_invoices.sql
# after 8b-4: replaced again in 0071, the journal's commands in reach
L0071=migrations/0071_reach_journal.sql
# replaced again in 0083, a linked document named only in reach
L0083=migrations/0083_events_in_reach.sql
files="$K $A $W $P migrations/0059_valuation.sql migrations/0065_invoices.sql migrations/0071_reach_journal.sql migrations/0083_events_in_reach.sql"
for f in $files; do
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
# not `cargo test -q`: it prints no "test <name> ... FAILED" line (found in M5, task 1)
run_tests() {
  if ! scripts/capped cargo build -q -p ledgerd -p tql -p ledger-sim >/dev/null 2>&1 || \
     ! scripts/capped cargo test -q -p ledger-sim --test answer_key --test world --no-run >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p ledger-gate --test dated_postings --no-run >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p ledgerd --test reports --no-run >/dev/null 2>&1; then echo "NOBUILD"; return; fi
  scripts/capped cargo test -p ledger-sim --test answer_key --test world --no-fail-fast 2>&1 | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
  scripts/capped cargo test -p ledger-gate --test dated_postings --no-fail-fast 2>&1 | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
  scripts/capped cargo test -p ledgerd --test reports --no-fail-fast 2>&1 | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
}

missed=0; caught=0; asked=0; all=0
if [ -n "${ONLY-}" ]; then echo "only the breaks that match: $ONLY"; else echo "every break is run: no ONLY is given"; fi
breaks() { # description, file, the text as it is (one line), the text broken
  local what="$1" src="$2" from="$3" to="$4" out failed
  all=$((all+1))
  if [ -n "${ONLY-}" ] && ! printf '%s\n' "$what" | grep -qE -- "$ONLY"; then echo "NOT ASKED $what"; return; fi
  asked=$((asked+1))
  if [ "$(grep -cF -- "$from" "$src")" != 1 ]; then echo "NOT RUN  $what (the text to break is not there exactly once)"; missed=$((missed+1)); return; fi
  FROM="$from" TO="$to" perl -0pi -e 's/\Q$ENV{FROM}\E/$ENV{TO}/' "$src"
  if git diff --quiet -- "$src"; then echo "NOT RUN  $what (the break changed nothing)"; missed=$((missed+1)); return; fi
  out="$(run_tests)"
  restore
  # a break that does not build proves nothing
  if grep -qE '^(NOBUILD|error: could not compile)' <<<"$out"; then echo "NOT RUN  $what (the broken code does not build)"; missed=$((missed+1)); return; fi
  failed="$(printf '%s\n' "$out" | grep -E '^FAIL ' | sed -E 's/^FAIL //' | sort -u)"
  if [ -n "$failed" ]; then
    caught=$((caught+1)); echo "CAUGHT   $what: $(printf '%s\n' "$failed" | wc -l) test(s) fail"; printf '%s\n' "$failed" | sed 's/^/           /'
  else
    missed=$((missed+1)); echo "MISSED   $what: no test fails"
  fi
}

breaks "a posted hold takes effect at the service's clock, whatever day it is given" $L0071 \
  "                                                               'effective_at', resolution -> 'effective_at'), h.id);" "                                                               'effective_at', null::jsonb), h.id);"
breaks "a reversal takes effect at the service's clock, whatever day it is given" $L0083 \
  "  undone := kernel.reverse_entries(first_event, reversal -> 'effective_at');" "  undone := kernel.reverse_entries(first_event, null::jsonb);"
breaks "the replay does not give the world's time to a posted hold" $P \
  "    if matches!(command.name.as_str(), \"hold.post\" | \"event.reverse\")" "    if false"
breaks "a recheck's adjustment is kept under the day of its command" $W \
  "            key.on_day(&command.effective.unwrap_or(date).to_string());" "            key.on_day(&date.to_string());"
breaks "a movement counts before the day it takes effect" $A \
  "            if on.as_str() <= day {" "            if true {"
breaks "a movement of the day itself is left out" $A \
  "            if on.as_str() <= day {" "            if on.as_str() < day {"
breaks "a movement is kept under no day" $A \
  "            if let Some(day) = &self.day {" "            if let Some(day) = self.day.as_ref().filter(|_| false) {"

if run_tests | grep -qE '^(FAIL |NOBUILD|error: could not compile)'; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks: $caught caught, $missed missed or not run"
echo "ran $asked of $all breaks"
[ "$asked" -gt 0 ] || { echo "no break matches: nothing is proved"; exit 2; }
[ "$missed" -eq 0 ] && exit 1 || exit 2
