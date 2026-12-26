#!/usr/bin/env bash
# The tests of M7's task 5b, tested: each line below breaks, on purpose, a promise of the business's own measures
# (RPT-007, RPT-008, RPT-014). Then the builder's tests, the gate's measure tests and the measures through ledgerd and
# tql are run. Every break must make at least one of them fail. The files are restored after each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the files it changes:
#   verification/M7/T5b-measures-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
M=migrations/0042_business_measures.sql
# M8, task 8a: 0056 replaced control.define_measure; task 8b-1: 0057 replaces it again, and control.retire_measure.
# The five breaks in them are anchored there now
N=migrations/0057_pack_business_measures.sql
B=crates/ledger-control/src/reports.rs
R=crates/ledger-gate/src/reports.rs
files="$M $N $B $R"
for f in $files; do
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
# not `cargo test -q`: it prints no "test <name> ... FAILED" line (found in M5, task 1)
run_tests() {
  if ! scripts/capped cargo build -q -p ledgerd -p tql -p ledger-sim >/dev/null 2>&1 || \
     ! scripts/capped cargo test -q -p ledger-control --test reports --no-run >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p ledger-gate --test measures --no-run >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p ledgerd --test reports --no-run >/dev/null 2>&1; then echo "NOBUILD"; return; fi
  scripts/capped cargo test -p ledger-control --test reports --no-fail-fast 2>&1 | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
  scripts/capped cargo test -p ledger-gate --test measures --no-fail-fast 2>&1 | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
  scripts/capped cargo test -p ledgerd --test reports --no-fail-fast 2>&1 | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
}

missed=0; caught=0
breaks() { # description, file, the text as it is (one line), the text broken
  local what="$1" src="$2" from="$3" to="$4" out failed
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

breaks "defining a measure again leaves its earlier version live" $N \
  "   where m.business_id = b and m.code = code and m.kind = 'business' and m.retired_event_id is null;" "   where m.business_id = b and m.code = code and m.kind = 'business' and m.retired_event_id is null and false;"
breaks "a retired measure is still a measure" $N \
  "   where m.business_id = b and m.subject_code = held.subject_code and m.code = code and m.version = held.version;" "   where m.business_id = b and m.subject_code = held.subject_code and m.code = code and m.version = held.version and false;"
breaks "a base measure is retired by the business" $N \
  "  if held.kind = 'base' then" "  if false then"
breaks "a measure's places may be any number" $N \
  "  if places not between 0 and 6 then" "  if false then"
# 0057's define_measure is the only function there that counts the next version: the break is on that line again
breaks "the next version is not the next" $N \
  "  select coalesce(pg_catalog.max(m.version), 0) + 1 into next_version" "  select coalesce(pg_catalog.max(m.version), 0) + 2 into next_version"
breaks "a base measure's code is the business's to define" $B \
  "    if base_measure(model, code).is_some() {" "    if false {"
breaks "an expression that is not a number is a measure" $B \
  "    if checked.ty() != &Type::Number {" "    if false {"
breaks "a business measure is not rounded to its places" $B \
  "                .rounded(self.places)" "                .rounded(6)"
breaks "a row that cannot be worked out does not say so" $B \
  "                        problems.push((column.code.clone(), why));" "                        drop(why);"
breaks "what a business measure reads is summed only when asked for" $B \
  "                if !measures.iter().any(|summed| summed.code == read.code) {" "                if false {"
breaks "what a business measure reads is summed again when asked for" $B \
  "                if !measures.iter().any(|summed| summed.code == read.code) {" "                if true {"
breaks "a model's business measure may have any places" $B \
  "                    if expression.trim().is_empty() || places > 6 {" "                    if expression.trim().is_empty() || places > 600 {"
breaks "the answer leaves out its notes" $R \
  "            \"notes\": notes," "            \"notes\": Vec::<Value>::new(),"
breaks "the answer does not say what a business measure read" $R \
  "                    if !used.uses.is_empty() {" "                    if false {"
breaks "the model leaves out the business's measures" $R \
  "           and m.retired_event_id is null \\" "           and m.retired_event_id is null and m.kind = 'base' \\"
breaks "a retired measure stays in the model" $R \
  "           and m.retired_event_id is null \\" "           and (m.retired_event_id is null or m.kind = 'business') \\"

if run_tests | grep -qE '^(FAIL |NOBUILD|error: could not compile)'; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks: $caught caught, $missed missed or not run"
[ "$missed" -eq 0 ] && exit 1 || exit 2
