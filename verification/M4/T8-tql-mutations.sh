#!/usr/bin/env bash
# The tests of M4, task 8, tested: each line below breaks what tql gives people and agents in one way, on purpose,
# and the tests of the gate, control, the service and tql are run. Every break must make at least one test fail, and keep the code valid, so that it
# fails the test it is for (M2, task 2). The files are restored after each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the files it changes:
#   . .dev/local.env && scripts/dev-db up && verification/M4/T8-tql-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
files="crates/ledger-gate/src/lib.rs crates/ledger-gate/src/handlers/reads.rs crates/ledgerd/src/serve.rs crates/tql/src/main.rs"
for f in $files; do
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
# The migrations are built into the kernel crate, and the service's tests run the built tql: both are rebuilt first.
run_tests() {
  touch crates/ledger-kernel/src/lib.rs
  if ! scripts/capped cargo build -p tql -p ledgerd >/dev/null 2>&1; then echo "NOBUILD"; return; fi
  scripts/capped cargo test -p ledger-gate -p ledgerd -p tql --test describe --test tql_service --test tql --no-fail-fast 2>&1
}


missed=0; caught=0
breaks() { # description, file, the text as it is, the text broken
  local what="$1" src="$2" from="$3" to="$4" out failed
  # ONLY=<pattern>: run only the breaks whose description matches it (grep -E)
  if [ -n "${ONLY-}" ] && ! printf '%s\n' "$what" | grep -qE -- "$ONLY"; then return; fi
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
R=crates/ledger-gate/src/handlers/reads.rs
S=crates/ledgerd/src/serve.rs
T=crates/tql/src/main.rs
breaks "describe lists every rule, not those that apply" $G \
  '                if applies == resource || applies == format!("group:{group}") || applies == "*" {' '                if true {'
breaks "describe gives a read a command's error codes" $G \
  '                                ErrorCode::Error | ErrorCode::Invalid | ErrorCode::Forbidden' '                                ErrorCode::Error | ErrorCode::Invalid | ErrorCode::Forbidden | ErrorCode::Refused'
breaks "the example leaves out the required inputs" $G \
  '    let shown = |spec: &&InputSpec| spec.required || shown_too.contains(&spec.name.as_str());' '    let shown = |spec: &&InputSpec| !spec.required;'
breaks "status forgets the last verification" $R \
  '                gate.note_verified(&outcome, at);' '                let _ = &outcome;'
breaks "the cursor repeats the last event" $G \
  '                let next = (full || more).then(|| format!("{CURSOR_PREFIX}{through:x}"));' '                let next = (full || more).then(|| format!("{CURSOR_PREFIX}{:x}", through - 1));'
breaks "a full page says it is the last" $G \
  '                let full = events.len() as i64 == limit;' '                let full = events.len() as i64 == limit + 1;'
breaks "fields keeps every field" $G \
  '                let events: Vec<Value> = match &fields {' '                let events: Vec<Value> = match &None::<Vec<String>> {'
breaks "the cursor is not read" $G \
  '            None => None,' '            _ => None,'
breaks "the service has no describe" $S \
  '        .route("/v1/commands/{name}", post(command).get(describe))' '        .route("/v1/commands/{name}", post(command))'
breaks "the query keeps codes as text" $S \
  '        InputKind::Codes => Value::Array(' '        InputKind::Codes if !text.is_empty() => Value::String(text), InputKind::Codes => Value::Array('
breaks "a pipe gets a table" $T \
  '    let output = output.unwrap_or(if std::io::stdout().is_terminal() {' '    let output = output.unwrap_or(if !std::io::stdout().is_terminal() {'
breaks "--output table is ignored" $T \
  '                    Some("table") => Output::Table,' '                    Some("table") => Output::Json,'
breaks "commands lists no read" $T \
  '                .chain(registry.reads.iter().map(|info| (info, "read")))' '                .chain(registry.reads.iter().take(0).map(|info| (info, "read")))'
breaks "describe asks by words, not the name" $T \
  '                words[1..].join(".")' '                words[1..].join(" ")'
breaks "status is not status.get" $T \
  '        "status.get".to_string()' '        "status".to_string()'
breaks "a refusal's line has no rule" $T \
  '                Some(rule) => shown.push_str(&format!("{code}: {}: {}\n", rule.id, body.message)),' '                Some(_) => shown.push_str(&format!("{code}: {}\n", body.message)),'
breaks "codes go to a read as JSON text" $T \
  '                Value::Array(list) => list' '                Value::Array(list) if list.is_empty() => list'
# moved by this task (re-anchored in its own script; run here again)
breaks "M1 T7: the exit code does not follow the envelope" $T \
  '            let code = reply.exit_code();' '            let code = 0;'

if run_tests | grep -qE '^(test .* \.\.\. FAILED$|NOBUILD|error: could not compile)'; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks caught: $caught; missed: $missed"
[ $((caught+missed)) -gt 0 ] || { echo "no break matches: nothing is proved"; exit 2; }
[ "$missed" -eq 0 ] || exit 2
exit 1
