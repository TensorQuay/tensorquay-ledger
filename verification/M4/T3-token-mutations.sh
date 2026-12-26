#!/usr/bin/env bash
# The tests of M4, task 3, tested: each line below breaks the state token in one way, on purpose, and the tests of the
# gate, the service (through tql) and tql are run. The last two are breaks of M1 whose lines this task changed (also in
# their own scripts, with their new text), run again where they are now. Every break must make at least one test fail, and keep the code valid,
# so that it fails the test it is for (M2, task 2). The files are restored after each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the files it changes:
#   . .dev/local.env && scripts/dev-db up && verification/M4/T3-token-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
# M4, task 4 (30 November 2026): where a command lands is now found for every command (rules apply there), and a
# reply is built from what was done (with its warnings); the breaks that pointed at those lines point there now.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
files="crates/tql/src/main.rs crates/ledger-gate/src/lib.rs crates/ledger-gate/src/token.rs crates/ledger-gate/src/handlers/journal.rs crates/ledger-gate/src/handlers/master_data.rs migrations/0018_state_token.sql migrations/0035_hot_path.sql"
for f in $files; do
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
# The migrations are built into the kernel crate, and the service's tests run the built tql: both are rebuilt first.
run_tests() {
  touch crates/ledger-kernel/src/lib.rs
  if ! scripts/capped cargo build -p tql -p ledgerd >/dev/null 2>&1; then echo "NOBUILD"; return; fi
  scripts/capped cargo test -p ledger-gate -p tql --test documents --test token --test tql --no-fail-fast 2>&1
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
T=crates/ledger-gate/src/token.rs
H=crates/ledger-gate/src/handlers
M=migrations/0018_state_token.sql
L0035=migrations/0035_hot_path.sql
breaks "a commit's token is not checked" $G \
  '            token::check(carried, command, &inputs_digest, &versions)?;' '            let _ = (carried, &inputs_digest);'
breaks "a token binds the command but not its inputs" $T \
  '    if body["c"] != json!(command) || body["d"] != json!(digest) {' '    if body["c"] != json!(command) {'
breaks "the versions are not compared" $T \
  '        if was != *now {' '        if false {'
breaks "a journal depends on no balance" $H/journal.rs \
  '            if let Some(account) = line["account"].as_str() {' '            if let Some(account) = None::<&str> {'
breaks "a new version depends on no record" $H/master_data.rs \
  '        reads.record(kind, code);' '        let _ = (kind, code);'
breaks "a balance's version is read without its lock" $L0035 \
  '         for update;' '         ;'
breaks "a record's version is read without its lock" $L0035 \
  '      perform 1 from kernel.party p where p.business_id = b and upper(p.code) = upper(r.code) for update;' '      perform 1 from kernel.party p where p.business_id = b and upper(p.code) = upper(r.code);'
breaks "a preview gives no token" $G \
  '                token: Some(token::issue(command, &inputs_digest, &versions)),' '                token: None,'
breaks "M1 T5 (moved): a dry run is called a result" $G \
  'Reply::preview(&correlation, done.result)' 'Reply::result(&correlation, done.result)'
breaks "M1 T7 (moved): a read takes a key" crates/tql/src/main.rs \
  '    if !is_command' '    if false'

if run_tests | grep -qE '^(test .* \.\.\. FAILED$|NOBUILD|error: could not compile)'; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks caught: $caught; missed: $missed"
[ "$missed" -eq 0 ] || exit 2
exit 1
