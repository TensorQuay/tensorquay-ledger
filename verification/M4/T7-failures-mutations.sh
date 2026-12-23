#!/usr/bin/env bash
# The tests of M4, task 7, tested: each line below breaks the handling of failures in one way, on purpose, and the
# tests of the gate, control and the service are run, with and without the fault points. Every break must make at least one test fail, and keep the code valid, so that it
# fails the test it is for (M2, task 2). The files are restored after each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the files it changes:
#   . .dev/local.env && scripts/dev-db up && verification/M4/T7-failures-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
files="crates/ledger-gate/src/lib.rs crates/ledgerd/src/serve.rs"
for f in $files; do
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
# The migrations are built into the kernel crate, and the service's tests run the built tql: both are rebuilt first.
run_tests() {
  touch crates/ledger-kernel/src/lib.rs
  if ! scripts/capped cargo build -p tql -p ledgerd >/dev/null 2>&1; then echo "NOBUILD"; return; fi
  scripts/capped cargo test -p ledger-gate -p ledgerd --features fault-points --no-fail-fast --test fault_points --test crash 2>&1
  if ! scripts/capped cargo build -p tql -p ledgerd >/dev/null 2>&1; then echo "NOBUILD"; return; fi
  scripts/capped cargo test -p ledger-gate -p ledger-control -p ledgerd --no-fail-fast 2>&1
}


missed=0; caught=0
breaks() { # description, file, the text as it is, the text broken
  local what="$1" src="$2" from="$3" to="$4" out failed
  if [ "$(grep -cF -- "$from" "$src")" != 1 ]; then echo "NOT RUN  $what (the text to break is not there exactly once)"; missed=$((missed+1)); return; fi
  FROM="$from" TO="$to" perl -0pi -e 's/\Q$ENV{FROM}\E/$ENV{TO}/' "$src"
  out="$(run_tests)"
  restore
  # a break that does not build proves nothing
  if grep -qE '^(NOBUILD|error: could not compile)' <<<"$out"; then echo "NOT RUN  $what (the broken code does not build)"; missed=$((missed+1)); return; fi
  failed="$(printf '%s\n' "$out" | grep -E '^test .* \.\.\. FAILED$' | sed -E 's/^test (.*) \.\.\. FAILED$/\1/' | sort -u)"
  if [ -n "$failed" ]; then
    caught=$((caught+1)); echo "CAUGHT   $what: $(printf '%s\n' "$failed" | wc -l) test(s) fail"; printf '%s\n' "$failed" | sed 's/^/           /'
  else
    missed=$((missed+1)); echo "MISSED   $what: no test fails"
  fi
}

# A break must be written on one line: the check that it is there exactly once reads each line as its own pattern.

G=crates/ledger-gate/src/lib.rs
S=crates/ledgerd/src/serve.rs
breaks "no transaction has a time limit" $G \
  '        format!("{}ms", self.statement_timeout.as_millis().max(1))' '        "0".to_string()'
breaks "the default limit is a minute" $G \
  'pub const DEFAULT_STATEMENT_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(10);' 'pub const DEFAULT_STATEMENT_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(60);'
breaks "the gate ignores the limit it is given" $G \
  '        self.statement_timeout = limit;' '        let _ = limit;'
breaks "the service does not give its limit to the gate" $S \
  '            let gate = with_fault_point(gate.with_statement_timeout(limit));' '            let gate = with_fault_point(gate.with_statement_timeout(ledger_gate::DEFAULT_STATEMENT_TIMEOUT));'
breaks "a limit that cannot be read is ignored" $S \
  '                return ExitCode::from(78);' '                ledger_gate::DEFAULT_STATEMENT_TIMEOUT'
breaks "the database away may not be retried" $G \
  '    ErrorBody::new(ErrorCode::Error, "the record could not be read or written").retry()' '    ErrorBody::new(ErrorCode::Error, "the record could not be read or written")'
breaks "the point before the event does not stop the process" $G \
  '            std::process::abort();' '            eprintln!("fault point passed");'
breaks "the second entry of the plan is not posted" $G \
  '            kernel_call(&mut tx, "select kernel.post_entry($1)", second).await?;' '            let _ = second;'
breaks "a normal build obeys the fault point" $S \
  '    gate // a normal build: no fault point, whatever the environment says' '    if std::env::var_os("LEDGER_FAULT_POINT").is_some() { std::process::abort() } gate'

if run_tests | grep -qE '^(test .* \.\.\. FAILED$|NOBUILD|error: could not compile)'; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks caught: $caught; missed: $missed"
[ "$missed" -eq 0 ] || exit 2
exit 1
