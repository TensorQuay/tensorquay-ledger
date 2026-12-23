#!/usr/bin/env bash
# The tests of M1's sixth task, tested: each line below breaks the service in one way, on purpose, and the tests of
# ledgerd are run. Every break must make at least one
# test fail. The file is restored after each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the files it changes:
#   . .dev/local.env && scripts/dev-db up && verification/M1/T6-service-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
files="crates/ledgerd/src/serve.rs"
for f in $files; do
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
run_tests() { scripts/capped cargo test -p ledgerd --test serve --no-fail-fast 2>&1; }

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

F=crates/ledgerd/src/serve.rs
# A break must be written on one line: the check that it is there exactly once reads each line as its own pattern.
breaks "an address beyond this machine is accepted" $F \
  'if !address.ip().is_loopback() {' 'if false && !address.ip().is_loopback() {'
breaks "it listens on every address of the machine" $F \
  'let listener = match tokio::net::TcpListener::bind(address).await {' 'let listener = match tokio::net::TcpListener::bind(SocketAddr::new(std::net::Ipv4Addr::UNSPECIFIED.into(), address.port())).await {'
breaks "it signs in as the owner of the schema" $F \
  'let settings = match Settings::from_env(Role::App) {' 'let settings = match Settings::from_env(Role::Owner) {'
breaks "health does not reach the database" $F \
  'match sqlx::query("select 1").execute(&service.pool).await {' 'match sqlx::query("select 1 from no_such_table").execute(&service.pool).await {'
breaks "an unknown path gets no envelope" $F \
  '.fallback(nowhere)' ''
breaks "a wrong method gets no envelope" $F \
  '.method_not_allowed_fallback(wrong_method)' ''
# M5, task 1: the stop also listens for the input closing when asked (LEDGER_STOP_WITH_STDIN); the line moved, the
# break is the same.
breaks "SIGTERM does not stop it cleanly" $F \
  '.with_graceful_shutdown(stopped(input_closed))' ''
breaks "a dry run commits" $F \
  '("dry_run", "true") => dry_run = true,' '("dry_run", "true") => dry_run = false,'
# "a preview needs a key" retired in M5, task 1c: since M2, task 4 the gate supplies a preview's key (its own break,
# M2 task 4), and the same default here was removed, as no test could reach it
breaks "invalid input is answered 200" $F \
  'Some(ErrorCode::Invalid) => StatusCode::BAD_REQUEST,' 'Some(ErrorCode::Invalid) => StatusCode::OK,'
breaks "a refusal is answered as invalid input" $F \
  'Some(ErrorCode::Refused) => StatusCode::UNPROCESSABLE_ENTITY,' 'Some(ErrorCode::Refused) => StatusCode::BAD_REQUEST,'
breaks "a conflict is answered as a refusal" $F \
  'Some(ErrorCode::Conflict) => StatusCode::CONFLICT,' 'Some(ErrorCode::Conflict) => StatusCode::UNPROCESSABLE_ENTITY,'

if run_tests | grep -qE '^(test .* \.\.\. FAILED$|NOBUILD|error: could not compile)'; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks caught: $caught; missed: $missed"
[ "$missed" -eq 0 ] || exit 2
exit 1
