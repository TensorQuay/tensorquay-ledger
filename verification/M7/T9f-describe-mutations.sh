#!/usr/bin/env bash
# The tests of M7's task 9f, part 1 tested: each line below breaks, on purpose, a promise of `business.describe` or of
# `ledger_control::may_run` (design m7-shared-services.md, "Task 9f in detail: what the first scored runs taught"; case
# SET-024). Each break runs may_run's unit tests, the gate's tests of the read, and the test through the running
# service and `tql` and MCP; every break must make at least one of them fail. The files are restored after each.
#
# Run from the root of the repository, with Docker and the development database up, and nothing unstaged in the files
# it changes:
#   CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=8 verification/M7/T9f-describe-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
[ -f "$root/.dev/local.env" ] && . "$root/.dev/local.env"
D=crates/ledger-gate/src/describe.rs
C=crates/ledger-control/src/lib.rs
R=crates/ledger-gate/src/handlers/mod.rs
files="$D $C $R"
for f in $files; do
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
# not `cargo test -q`: it prints no "test <name> ... FAILED" line (found in M5, task 1)
failed_of() { sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'; }
run_all() {
  if ! scripts/capped cargo test -q -p ledger-control --lib --no-run >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p ledger-gate --test business_describe --no-run >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p ledgerd --test business_describe --no-run >/dev/null 2>&1 \
     || ! scripts/capped cargo build -q -p tql >/dev/null 2>&1; then echo "NOBUILD"; return; fi
  { scripts/capped cargo test -p ledger-control --lib --no-fail-fast may_run 2>&1
    scripts/capped cargo test -p ledger-gate --test business_describe --no-fail-fast 2>&1
    scripts/capped cargo test -p ledgerd --test business_describe --no-fail-fast 2>&1; } | failed_of
}
runner=all

missed=0; caught=0
breaks() { # description, file, the text as it is (one line), the text broken; run by $runner
  local what="$1" src="$2" from="$3" to="$4" out failed
  # ONLY=<pattern>: run only the breaks whose description matches it
  if [ -n "${ONLY-}" ] && ! printf '%s\n' "$what" | grep -qE -- "$ONLY"; then return; fi
  if [ "$(grep -cF -- "$from" "$src")" != 1 ]; then echo "NOT RUN  $what (the text to break is not there exactly once)"; missed=$((missed+1)); return; fi
  FROM="$from" TO="$to" perl -0pi -e 's/\Q$ENV{FROM}\E/$ENV{TO}/' "$src"
  if git diff --quiet -- "$src"; then echo "NOT RUN  $what (the break changed nothing)"; missed=$((missed+1)); return; fi
  out="$(run_$runner)"
  restore
  # a break that does not build proves nothing
  if grep -qE '^(NOBUILD|error: could not compile)' <<<"$out"; then echo "NOT RUN  $what (the broken code does not build)"; missed=$((missed+1)); return; fi
  failed="$(printf '%s\n' "$out" | grep -E '^FAIL ' | sed -E 's/^FAIL +//' | sort -u)"
  if [ -n "$failed" ]; then
    caught=$((caught+1)); echo "CAUGHT   $what: $(printf '%s\n' "$failed" | wc -l) test(s) fail"; printf '%s\n' "$failed" | sed 's/^/           /'
  else
    missed=$((missed+1)); echo "MISSED   $what: no test fails"
  fi
}


# --- may_run (ledger-control) -----------------------------------------------------------------------------------------
breaks "may_run lists what the caller may not use" $C \
  '            if let Ok(permit) = authorize_on(holdings, now, principal, name, group, &no_inputs) {' \
  '            if let Ok(permit) = authorize_on(holdings, now, principal, name, group, &no_inputs).or_else(|_| authorize_on(&Holdings::of_installer(""), now, &Principal::built_in("installer"), name, group, &no_inputs)) {'
breaks "may_run does not ask again with a permission's inputs" $C \
  '                .find_map(|allowed| {' \
  '                .filter(|_| false).find_map(|allowed| {'
breaks "may_run calls a propose-only command runnable" $C \
  '                propose: !permit.may_run,' \
  '                propose: false,'
breaks "may_run takes a permission's words as one word" $C \
  '                        .map(|(input, words)| (input.clone(), as_listed(words)))' \
  '                        .map(|(input, words)| (input.clone(), words.clone()))'

# --- business.describe (ledger-gate) ----------------------------------------------------------------------------------
breaks "describe reads as the owner, not in the caller's session" $D \
  '        let mut tx = self.session(principal).await?;' \
  '        let mut tx = self.session(&Principal::built_in("owner")).await?;'
breaks "describe lists a closed SKU" $D \
  "                               where x.business_id = i.business_id and x.item_id = i.id and x.status = 'open'), '[]'), \\" \
  "                               where x.business_id = i.business_id and x.item_id = i.id), '[]'), \\"
breaks "describe gives items without their SKUs" $D \
  '                       "skus": row.get::<Value, _>(2)})' \
  '                       "skus": []})'
breaks "describe lists past fifty items" $D \
  '        .bind(ITEMS)' \
  '        .bind(ITEMS + 1)'
breaks "describe says nothing of the items past fifty" $D \
  '        let more_items = if count > ITEMS {' \
  '        let more_items = if count > ITEMS + 1 {'
breaks "describe lists a rule that only warns" $D \
  '            .filter(|rule| rules::holds(rule["effect"].as_str().unwrap_or_default()))' \
  '            .filter(|rule| rule["effect"] != json!("refuse"))'
breaks "describe lists the job's and the installer's commands" $D \
  '            .filter(|name| !theirs(name))' \
  '            .filter(|_| true)'
breaks "business.describe not registered" $R \
  '            Box::new(reads::business_describe()),' \
  '            // Box::new(reads::business_describe()),'

echo
echo "$caught caught, $missed missed or not run"
[ "$missed" = 0 ] && exit 1 || exit 2
