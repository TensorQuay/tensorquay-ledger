#!/usr/bin/env bash
# A pack's business measures (task 8b-1; design m8-shop-track.md, section 8.2), tested: each line below breaks, on
# purpose, the promise that a pack's business measure is installed by the installer after what it reads, kept as the
# pack's (the business can neither take its code nor retire it, nor the installer take the business's), removed with
# its pack, and that a measure's own filter the model does not hold is a fault, never a wider sum. Every break must
# make at least one of the tests named in run_tests fail. The file is restored after each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the files it changes:
#   verification/M8/T8b1-pack-business-measures-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
[ -f "$root/.dev/local.env" ] && . "$root/.dev/local.env"
C=crates/ledger-control/src/reports.rs
X=crates/ledger-control/src/expressions.rs
P=crates/ledger-services/src/packs/plan.rs
GP=crates/ledger-gate/src/packs.rs
Q=migrations/0057_pack_business_measures.sql
# task 8b-2's 0058 replaced control.pack_object_use, task 3's 0061 again, task 6b's 0068 again and task 8b-3's 0069
# again: its break is anchored there now
U=migrations/0069_variant_groupings.sql
# control.pack_object_use is replaced in 0077 (M8, what a removed pack leaves behind)
L0077=migrations/0077_settings_in_profile.sql
# these functions are replaced in 0079 (M8, the value of a setting taken back)
L0079=migrations/0079_setting_unset.sql
files="$C $X $P $Q $U $GP $L0077 $L0079"
for f in $files; do
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
# a break that does not build proves nothing: it is counted as missed
# not `cargo test -q`: it prints no "test <name> ... FAILED" line (found in M5, task 1)
run_tests() {
  if ! scripts/capped cargo build -q -p tql >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p ledger-control --test measure_windows --no-run >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p ledger-gate --test pack_business_measures --no-run >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p ledger-services --test pack_plan --no-run >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p ledgerd --test packs --no-run >/dev/null 2>&1; then
    echo "NOBUILD"; return
  fi
  scripts/capped cargo test -p ledger-control --test measure_windows --no-fail-fast 2>&1 \
    | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
  scripts/capped cargo test -p ledger-gate --test pack_business_measures --no-fail-fast 2>&1 \
    | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
  scripts/capped cargo test -p ledger-services --test pack_plan --no-fail-fast 2>&1 \
    | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
  scripts/capped cargo test -p ledgerd --test packs --no-fail-fast -- a_pack_s_business_measures 2>&1 \
    | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
}

missed=0; caught=0
breaks() { # description, file, the text as it is (one line), the text broken
  local what="$1" src="$2" from="$3" to="$4" out failed
  # ONLY=<pattern>: run only the breaks whose description matches it
  if [ -n "${ONLY-}" ] && ! printf '%s\n' "$what" | grep -qE -- "$ONLY"; then return; fi
  if [ "$(grep -cF -- "$from" "$src")" != 1 ]; then echo "NOT RUN  $what (the text to break is not there exactly once)"; missed=$((missed+1)); return; fi
  FROM="$from" TO="$to" perl -0pi -e 's/\Q$ENV{FROM}\E/$ENV{TO}/' "$src"
  if git diff --quiet -- "$src"; then echo "NOT RUN  $what (the break changed nothing)"; missed=$((missed+1)); return; fi
  out="$(run_tests)"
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

breaks "a pack's business measure kept as the business's" $Q \
  "          case when by_installer then 'pack' else 'business' end, ev);" "          'business', ev);"
breaks "the business takes a pack's measure's code" $Q \
  "  if found and held.origin = 'pack' and not by_installer then" "  if false then"
breaks "the installer takes the business's measure's code" $Q \
  "  if found and held.origin <> 'pack' and by_installer then" "  if false then"
breaks "the business retires a pack's measure" $Q \
  "  if held.origin = 'pack' then" "  if false then"
breaks "a pack's own business measures hold back its removal" $L0079 \
  "     where m.business_id = b and m.kind = 'business' and m.origin = 'business' and m.retired_event_id is null" \
  "     where m.business_id = b and m.kind = 'business' and m.retired_event_id is null"
breaks "the plan does not read what a business measure's expression names" $P \
  "                    let targets = if def.expressions.contains(&reference.input) {" "                    let targets = if false {"
breaks "an expression's right side not read for its names" $X \
  "                walk(right, found);" "                let _ = right;"
breaks "a code named in two sections is two objects" $P \
  "                    seen.push((def.kind, code.clone()));" "                    seen.push((def.name, code.clone()));"
breaks "a pack's business measure made by the installer's measure.install" $GP \
  "        command: \"measure.define\"," "        command: \"measure.install\","
breaks "a filter on a grouping the model does not hold is skipped, a wider sum" $C \
  "                None => faults.push(format!(" "                None => drop(format!("
breaks "a between with one value is taken" $C \
  "                \"between\" => filter.values.len() == 2," "                \"between\" => true,"

echo "caught $caught, missed $missed"
[ "$missed" -eq 0 ] && exit 1 || exit 2
