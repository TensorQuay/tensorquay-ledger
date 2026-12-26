#!/usr/bin/env bash
# The tests of M1's fifth task, tested: each line below breaks the gate in one way, on purpose, and the tests of
# ledger-gate are run. Every break must make at least one
# test fail. The file is restored after each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the files it changes:
#   . .dev/local.env && scripts/dev-db up && verification/M1/T5-gate-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
# M4, task 1 (30 November 2026) moved the commands into crates/ledger-gate/src/handlers/: the anchors that moved
# with them point there now, on the same faults.
# 30 November 2026 (scripts/check-break-anchors, case BLD-012): the breaks whose text later work had changed point at
# the same faults in the code as it is now.
# M4, task 3 (30 November 2026): the preview now carries its state token, and tql's check of a read takes
# --state-token too; the breaks that pointed at those lines point at the same faults there.
# M4, task 4 (30 November 2026): where a command lands is now found for every command (rules apply there), and a
# reply is built from what was done (with its warnings); the breaks that pointed at those lines point there now.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
files="crates/ledger-gate/src/lib.rs"
for f in $files; do
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
run_tests() { scripts/capped cargo test -p ledger-gate --test gate --no-fail-fast 2>&1; }

missed=0; caught=0
breaks() { # description, file, the text as it is, the text broken
  local what="$1" src="$2" from="$3" to="$4" out failed
  # ONLY=<pattern>: run only the breaks whose description matches it (grep -E)
  if [ -n "${ONLY-}" ] && ! printf '%s\n' "$what" | grep -qE -- "$ONLY"; then echo "NOT ASKED $what"; return; fi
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

F=crates/ledger-gate/src/lib.rs
breaks "a dry run commits instead of undoing" $F \
  '        if dry_run {' '        if false {'
breaks "a dry run is called a result" $F \
  'Reply::preview(&correlation, done.result)' 'Reply::result(&correlation, done.result)'
breaks "a repeated key is not looked up" $F \
  '}) = self.stored(key, digest).await?' \
  '}) = None::<Stored>'
breaks "a key reused with other inputs is taken as a replay" $F \
  'if stored_command == command && same && stored_actor == principal.actor {' 'if stored_command == command && stored_actor == principal.actor {'
breaks "a key reused is not a conflict" $F \
  '            ErrorCode::Conflict,' '            ErrorCode::Refused,'
breaks "a command may come without a key" $F \
  '.filter(|key| !key.is_empty())' '.or(Some("no-key"))'
breaks "the inputs are not checked" $F \
  'if let Err(message) = validate(&info.inputs, &given, "") {' 'if let Err(message) = Ok::<(), String>(()) {'
breaks "a refusal of the kernel comes back as invalid input" $F \
  '                    ErrorCode::Refused' '                    ErrorCode::Invalid'
breaks "a refusal comes back without its facts" $F \
  'body = body.with_fact(name, value.clone());' 'let _ = (name, value);'
breaks "the balances of one account show every account" $F \
  '($2::text is null or upper(a.code) = upper($2))' '($2::text is null or true)'
breaks "an unknown command has a handler of last resort" $F \
  'let Some(handler) = self.catalogue().command(command) else {' 'let Some(handler) = self.catalogue().command(command).or(self.catalogue().command("account.add")) else {'
# A break must be written on one line: the check that it is there exactly once reads each line as its own pattern.
# (Tried and dropped: letting any string through as a decimal changes nothing the tests can see, because the kernel
# refuses "two" as a quantity with a message that names the field too. Defence in depth.)

if run_tests | grep -qE '^(test .* \.\.\. FAILED$|NOBUILD|error: could not compile)'; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks caught: $caught; missed: $missed"
[ "$missed" -eq 0 ] || exit 2
exit 1
