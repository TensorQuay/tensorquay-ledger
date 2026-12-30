#!/usr/bin/env bash
# The tests of the correction of 7 December 2026, tested (design m6-foundation-exit.md, "a test service followed the
# time of day"): each line below breaks, on purpose, a promise of a pass over the jobs, of the setting LEDGER_JOBS, or
# of the test service itself. Then the gate's nightly and job tests and the service's job and HTTP tests are run. Every
# break must make at least one of them fail. The files are restored after each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the files it changes:
#   verification/M7/fix-night-services-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
J=crates/ledger-gate/src/jobs.rs
S=crates/ledgerd/src/serve.rs
H=crates/ledgerd/tests/support/mod.rs
Z=crates/ledger-kernel/src/testing.rs
files="$J $S $H $Z"
for f in $files; do
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
# not `cargo test -q`: it prints no "test <name> ... FAILED" line (found in M5, task 1)
run_tests() {
  if ! scripts/capped cargo build -q -p ledgerd >/dev/null 2>&1 || \
     ! scripts/capped cargo test -q -p ledger-gate --test jobs --test nightly --no-run >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p ledgerd --test jobs --test serve --no-run >/dev/null 2>&1; then echo "NOBUILD"; return; fi
  scripts/capped cargo test -p ledger-gate --test nightly --test jobs --no-fail-fast 2>&1 | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
  scripts/capped cargo test -p ledgerd --test jobs --test serve --no-fail-fast 2>&1 | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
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

# a pass over the kinds, at the gate
breaks "a pass runs a kind it was not given" $J \
  "            if !kinds.contains(&kind) {" "            if false {"
breaks "a pass does not run a kind that is due" $J \
  "                Ok(true) => pass.push((kind, self.run_job(kind, worker).await))," "                Ok(true) => continue,"
breaks "a kind whose hour cannot be read is passed over in silence" $J \
  "                    pass.push((kind, Err(problem)));" "                    let _ = problem;"
breaks "a kind whose hour cannot be read does not say why" $J \
  "                        format!(\"whether it is due is not known: {}\", problem.message);" "                        format!(\"{}\", problem.message);"

# the setting, in the service
breaks "the service runs every kind whatever it is told" $S \
  "            for (kind, run) in worker.gate.run_due_jobs(&jobs, &name).await {" "            for (kind, run) in worker.gate.run_due_jobs(&worker.gate.job_kinds(), &name).await {"
breaks "without the setting the service runs no job" $S \
  "        return Ok(kinds.to_vec());" "        return Ok(Vec::new());"
breaks "a word that is no kind is passed over" $S \
  "        .map(|word| job_kind(kinds, word.trim()))" "        .filter_map(|word| job_kind(kinds, word.trim()).ok().map(Ok))"
breaks "a space beside a comma is refused" $S \
  "        .map(|word| job_kind(kinds, word.trim()))" "        .map(|word| job_kind(kinds, word))"
breaks "a wrong value is refused without naming the setting" $S \
  "            \"LEDGER_JOBS is {text:?}: {problem}. Write the kinds this service runs with a comma between them, such \\" "            \"a setting is {text:?}: {problem}. Write the kinds this service runs with a comma between them, such \\"
breaks "the service does not say which jobs are its own" $S \
  "        \"ledgerd: the jobs of this service (LEDGER_JOBS): {}. Another kind is run by \`ledgerd job run <kind>\`.\"," "        \"ledgerd: started {}\","
breaks "the service says the jobs as written, not its own" $S \
  "        own.join(\", \")" "        text.split(',').collect::<Vec<_>>().join(\", \")"

# the test service and the test's zone
breaks "a test service runs the nightly jobs too" $H \
  "        .env(\"LEDGER_JOBS\", \"expire,follow-up\");" "        .env(\"LEDGER_NOT_JOBS\", \"expire,follow-up\");"
breaks "a test service does not stop with its input" $H \
  "        .env(\"LEDGER_STOP_WITH_STDIN\", \"1\")" "        .env(\"LEDGER_NOT_STOP\", \"1\")"
breaks "the zone of a test is three hours off" $Z \
  "        match (hour - utc).rem_euclid(24) {" "        match (hour - utc + 3).rem_euclid(24) {"

if run_tests | grep -qE '^(FAIL |NOBUILD|error: could not compile)'; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks: $caught caught, $missed missed or not run"
[ "$missed" -eq 0 ] && exit 1 || exit 2
