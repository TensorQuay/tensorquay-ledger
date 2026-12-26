#!/usr/bin/env bash
# The tests of M7's task 1, tested: each line below breaks, on purpose, a promise of the pack's manifest or of its
# plan (PCK-001, PCK-002). Then the planner's tests are run. Every break must make at least one of them fail. The files
# are restored after each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the files it changes:
#   verification/M7/T1-pack-plan-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
P=crates/ledger-services/src/packs/plan.rs
F=crates/ledger-services/src/packs/manifest.rs
files="$P $F"
for f in $files; do
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
# not `cargo test -q`: it prints no "test <name> ... FAILED" line (found in M5, task 1)
run_tests() {
  if ! scripts/capped cargo test -q -p ledger-services --test pack_plan --no-run >/dev/null 2>&1; then echo "NOBUILD"; return; fi
  scripts/capped cargo test -p ledger-services --test pack_plan --no-fail-fast 2>&1 | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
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

breaks "a step's key does not carry its pack's version" $P \
  "                                \"pack:{}@{}:{}:{code}\"," "                                \"pack:{}@0{}:{}:{code}\","
breaks "an unknown section is let through" $P \
  "        if known.list.iter().any(|def| def.name() == section.name) {" "        if true {"
breaks "an input the command does not take is let through" $P \
  "            None => fault(format!(\"{name}: {} takes no such input\", def.command))," "            None => {},"
breaks "a required input may be missing" $P \
  "        if !entry.contains_key(&spec.name) {" "        if false {"
breaks "a value of the wrong kind is let through" $P \
  "                if let Some(wanted) = misfit(spec, value) {" "                if let Some(wanted) = misfit(spec, value).filter(|_| false) {"
breaks "an object may be in a pack twice" $P \
  "                    if seen.contains(&(def.kind, code.clone())) {" "                    if false {"
breaks "a reference to nothing is let through" $P \
  "                        } else if !reference.core.contains(&target.as_str())" "                        } else if false"
breaks "a pack that is not required lends its objects" $P \
  "                                    && required.contains(&object.pack.as_str())" "                                        "
breaks "a step needs nothing of its own pack" $P \
  "                            if !needs.contains(&need) {" "                            if false {"
breaks "an expression is not parsed" $P \
  "            && let Err(problem) = ledger_control::expressions::parses(text)" "            && let Err(problem) = ledger_control::expressions::parses(\"1\")"
breaks "a requirement not installed is let through" $P \
  "            None => Some(\"it is not installed\".to_string())," "            None => None,"
breaks "a pack still installing meets a requirement" $P \
  "            Some(pack) if pack.state != \"installed\" => {" "            Some(pack) if pack.state == \"never\" => {"
breaks "a version of another major meets a requirement" $F \
  "        version.major == self.major && self.minor.is_none_or(|minor| minor == version.minor)" "        true && self.minor.is_none_or(|minor| minor == version.minor)"
breaks "every rule is a module rule" $P \
  "                                    Value::String(header.kind.layer().into())," "                                    Value::String(\"module\".into()),"
breaks "the digest is not of the file" $F \
  "                digest: digest(text.as_bytes())," "                digest: digest(b\"x\"),"
breaks "a kind that is none of the three is taken for a domain" $F \
  "            fault(\"kind: a pack is of the kind domain, country or trade\".into());" "            "

if run_tests | grep -qE '^(FAIL |NOBUILD|error: could not compile)'; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks: $caught caught, $missed missed or not run"
[ "$missed" -eq 0 ] && exit 1 || exit 2
