#!/usr/bin/env bash
# The tests of M7's task 5d, tested: each line below breaks, on purpose, a promise of a posting that says when it
# takes effect (KER-033, KER-034, RPT-002 month by month). Then the simulator's tests, the gate's dated postings and the
# office's year through ledgerd and tql are run. Every break must make at least one of them fail. The files are
# restored after each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the files it changes:
#   verification/M7/T5d-dated-postings-mutations.sh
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
files="$K $A $W $P migrations/0059_valuation.sql migrations/0065_invoices.sql"
for f in $files; do
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
# not `cargo test -q`: it prints no "test <name> ... FAILED" line (found in M5, task 1)
run_tests() {
  if ! scripts/capped cargo build -q -p ledgerd -p tql -p ledger-sim >/dev/null 2>&1 || \
     ! scripts/capped cargo build -q --tests -p ledger-sim -p ledger-gate -p ledgerd >/dev/null 2>&1; then echo "FAIL the build"; return; fi
  scripts/capped cargo test -p ledger-sim --test answer_key --test world --no-fail-fast 2>&1 | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p'
  scripts/capped cargo test -p ledger-gate --test dated_postings --no-fail-fast 2>&1 | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p'
  scripts/capped cargo test -p ledgerd --test reports --no-fail-fast 2>&1 | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p'
}

missed=0; caught=0
breaks() { # description, file, the text as it is (one line), the text broken
  local what="$1" src="$2" from="$3" to="$4" failed
  if [ "$(grep -cF -- "$from" "$src")" != 1 ]; then echo "NOT RUN  $what (the text to break is not there exactly once)"; missed=$((missed+1)); return; fi
  FROM="$from" TO="$to" perl -0pi -e 's/\Q$ENV{FROM}\E/$ENV{TO}/' "$src"
  if git diff --quiet -- "$src"; then echo "NOT RUN  $what (the break changed nothing)"; missed=$((missed+1)); return; fi
  failed="$(run_tests | grep -E '^FAIL ' | sed -E 's/^FAIL //' | sort -u)"
  restore
  if [ -n "$failed" ]; then
    caught=$((caught+1)); echo "CAUGHT   $what: $(printf '%s\n' "$failed" | wc -l) test(s) fail"; printf '%s\n' "$failed" | sed 's/^/           /'
  else
    missed=$((missed+1)); echo "MISSED   $what: no test fails"
  fi
}

breaks "a posted hold takes effect at the service's clock, whatever day it is given" $K \
  "                                                               'effective_at', resolution -> 'effective_at'), h.id);" "                                                               'effective_at', null::jsonb), h.id);"
breaks "a reversal takes effect at the service's clock, whatever day it is given" $L0065 \
  "  undone := kernel.reverse_entries(first_event, reversal -> 'effective_at');" "  undone := kernel.reverse_entries(first_event, null::jsonb);"
breaks "the replay does not give the world's time to a posted hold" $P \
  "    if matches!(command.name.as_str(), \"hold.post\" | \"event.reverse\") {" "    if false {"
breaks "a recheck's adjustment is kept under the day of its command" $W \
  "            key.on_day(&command.effective.unwrap_or(date).to_string());" "            key.on_day(&date.to_string());"
breaks "a movement counts before the day it takes effect" $A \
  "            if on.as_str() <= day {" "            if true {"
breaks "a movement of the day itself is left out" $A \
  "            if on.as_str() <= day {" "            if on.as_str() < day {"
breaks "a movement is kept under no day" $A \
  "            if let Some(day) = &self.day {" "            if let Some(day) = self.day.as_ref().filter(|_| false) {"

if run_tests | grep -qE '^FAIL '; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks: $caught caught, $missed missed or not run"
[ "$missed" -eq 0 ] && exit 1 || exit 2
