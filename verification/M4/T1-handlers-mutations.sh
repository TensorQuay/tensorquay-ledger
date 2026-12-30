#!/usr/bin/env bash
# The tests of M4, task 1, tested: each line below breaks the catalogue of handlers in one way, on purpose, and the
# tests of the gate and the service are run. Every break must make at least one test fail, and keep the code valid, so
# that it fails the test it is for (M2, task 2). The file is restored after each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the files it changes:
#   . .dev/local.env && scripts/dev-db up && verification/M4/T1-handlers-mutations.sh
# or only the breaks whose description matches a pattern (grep -E), the others said to be NOT ASKED:
#   ONLY="..." verification/M4/T1-handlers-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
files="crates/ledger-gate/src/handlers/mod.rs crates/ledger-gate/src/handlers/access.rs crates/ledger-gate/src/handlers/journal.rs crates/ledger-gate/src/handlers/master_data.rs crates/ledger-gate/src/handlers/reads.rs"
for f in $files; do
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
run_tests() {
  scripts/capped cargo test -p ledger-gate --test actors --test dimensions --test handlers --test imports --test parties --test redact_merge --test registry_version --test roles --test scope --no-fail-fast 2>&1
}


missed=0; caught=0
all=0; asked=0
if [ -n "${ONLY-}" ]; then echo "only the breaks that match: $ONLY"; else echo "every break is run: no ONLY is given"; fi
breaks() { # description, file, the text as it is, the text broken
  local what="$1" src="$2" from="$3" to="$4" out failed
  all=$((all+1))
  if [ -n "${ONLY-}" ] && ! printf '%s\n' "$what" | grep -qE -- "$ONLY"; then echo "NOT ASKED $what"; return; fi
  asked=$((asked+1))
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

H=crates/ledger-gate/src/handlers
breaks "the catalogue answers any name with its first handler" $H/mod.rs \
  '            .find(|(command, _)| command == name)' '            .find(|_| true)'
breaks "the contract lists a command twice" $H/mod.rs \
  '            Box::new(master_data::item_add()),' '            Box::new(master_data::item_add()), Box::new(master_data::item_add()),'
breaks "a definition changes in the move" $H/master_data.rs \
  '        summary: "Add an account: a place that holds money or things".into(),' '        summary: "Add an account".into(),'
breaks "hold.post voids the hold" $H/journal.rs \
  '        action: "post",' '        action: "void",'
breaks "the event keeps every input, personal ones too" $H/mod.rs \
  '        self.keep = keep;' '        let _ = keep;'
breaks "a command's own check of the request is skipped" $H/mod.rs \
  '        (self.check)(request)' '        { let _ = request; Ok::<(), String>(()) }'
# M8, after fix-reach-2: asked before the command runs too, by the same lookup: the break is in it
breaks "the tree's commands land only where the kernel wrote" $H/mod.rs \
  '    let codes: Vec<String> = ["unit", "under"]' '    let codes: Vec<String> = ["none", "none"]'
breaks "a credential's secret is never shown" $H/access.rs \
  '            let shown_once = Some(("credential", ledger_control::credential(id, &random)));' '            let shown_once: Option<(&str, String)> = None; let _ = (id, &random);'
breaks "asking who you are needs the audit group" $H/reads.rs \
  'const SELF: &str = "self";' 'const SELF: &str = "audit";'

if run_tests | grep -qE '^(test .* \.\.\. FAILED$|NOBUILD|error: could not compile)'; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks caught: $caught; missed: $missed"
echo "ran $asked of $all breaks"
[ "$missed" -eq 0 ] || exit 2
exit 1
