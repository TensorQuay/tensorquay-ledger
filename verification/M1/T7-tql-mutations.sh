#!/usr/bin/env bash
# The tests of M1's seventh task, tested: each line below breaks tql in one way, on purpose, and the tests of
# tql are run. Every break must make at least one
# test fail. The file is restored after each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the files it changes:
#   . .dev/local.env && scripts/dev-db up && verification/M1/T7-tql-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
# M4, task 3 (30 November 2026): the preview now carries its state token, and tql's check of a read takes
# --state-token too; the breaks that pointed at those lines point at the same faults there.
# M4, task 8 (30 November 2026): a reply's exit code is now read where every answer of the service is checked
# (`enveloped`), shared with `tql describe`; the break points there.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
files="crates/tql/src/main.rs"
for f in $files; do
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
run_tests() { scripts/capped cargo test -p tql --no-fail-fast 2>&1; }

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

F=crates/tql/src/main.rs
# A break must be written on one line: the check that it is there exactly once reads each line as its own pattern.
breaks "a dry run is sent as a commit" $F \
  'post = post.query("dry_run", "true");' 'post = post.query("dry_run", "false");'
breaks "the key given is not used" $F \
  'let key = call.key.unwrap_or_else(|| local_id("tql"));' 'let key = local_id("tql");'
breaks "a command is sent without its key" $F \
  'post = post.header(IDEMPOTENCY_HEADER, key.as_str());' 'post = post.header("X-Nothing", key.as_str());'
breaks "a read loses its inputs" $F \
  'get = get.query(field, text.as_str());' 'let _ = (field, text);'
breaks "the exit code does not follow the envelope" $F \
  '            let code = reply.exit_code();' '            let code = 0;'
breaks "an error status is taken as a failed call" $F \
  '.http_status_as_error(false)' '.http_status_as_error(true)'
breaks "the service away may not be retried" $F \
  'error = error.retry();' 'let _ = &mut error;'
breaks "a list of records is named in the plural" $F \
  "InputKind::Records => name.strip_suffix('s').map(str::to_string).unwrap_or(name)," 'InputKind::Records => name,'
breaks "a required input is not checked" $F \
  'if !call.inputs.contains_key(&spec.name) {' 'if false && !call.inputs.contains_key(&spec.name) {'
breaks "a whole number is sent as text" $F \
  'InputKind::Integer => text.parse::<i64>().map(Value::from).map_err(|_| {' 'InputKind::Integer => text.parse::<i64>().map(|_| Value::String(text.to_string())).map_err(|_| {'
breaks "an unknown field of a record is sent" $F \
  'let Some(field_spec) = spec.fields.iter().find(|candidate| candidate.name == field) else {' 'let Some(field_spec) = spec.fields.iter().find(|candidate| candidate.name == field).or(spec.fields.first()) else {'
breaks "a flag at the end takes no value and is not named" $F \
  'Some(value) if !value.starts_with("--") => Ok(value.clone()),' 'Some(value) => Ok(value.clone()), None => Ok(String::new()), Some(_) if false => Ok(String::new()),'
breaks "a read takes a key" $F \
  '    if !is_command' '    if false'
breaks "json and input flags are mixed" $F \
  'if !call.inputs.is_empty() {' 'if false {'

if run_tests | grep -qE '^(test .* \.\.\. FAILED$|NOBUILD|error: could not compile)'; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks caught: $caught; missed: $missed"
[ "$missed" -eq 0 ] || exit 2
exit 1
