#!/usr/bin/env bash
# The settings of a profile (milestone M8), tested: each line below breaks, on purpose, a promise of it. A second shop made
# from the first one's profile has its settings; what may be a business's own (a text, what changes from a date, what a pack
# says so of) is left out and named, never its value, and asked for when the profile is applied. Every break must make at
# least one of the tests named in run_tests fail. The files are restored after each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the files it changes:
#   verification/M8/profile-settings-mutations.sh
# or only the breaks whose description holds some words:
#   ONLY="along" verification/M8/profile-settings-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
[ -f "$root/.dev/local.env" ] && . "$root/.dev/local.env"
K=migrations/0077_settings_in_profile.sql
F=crates/ledger-services/src/profiles.rs
L=crates/ledger-services/src/packs/plan.rs
# these functions are replaced in 0079 (M8, the value of a setting taken back)
L0079=migrations/0079_setting_unset.sql
files="$K $F $L $L0079"
for f in $files; do
  if ! git ls-files --error-unmatch -- "$f" >/dev/null 2>&1; then echo "$f is not known to git: stage it first" >&2; exit 64; fi
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
# a break that does not build proves nothing: it is counted as missed (the module's migrations are built into it)
# not `cargo test -q`: it prints no "test <name> ... FAILED" line (found in M5, task 1)
run_tests() {
  if ! scripts/capped cargo build -q -p ledgerd -p tql >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p ledgerd --test packs --test profiles --test shop_from_nothing --no-run >/dev/null 2>&1; then
    echo "NOBUILD"; return
  fi
  scripts/capped cargo test -p ledgerd --test shop_from_nothing --test profiles --test packs --no-fail-fast 2>&1 \
    | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
}

missed=0; caught=0
once() { # the text is in the file exactly once (it may span lines)
  [ "$(FROM="$2" perl -0ne 'print scalar(() = /\Q$ENV{FROM}\E/g)' "$1")" = 1 ]
}
# description, file, the text as it is, the text broken; and for a break in two places, the second text as it is and
# broken
breaks() {
  local what="$1" src="$2" from="$3" to="$4" from2="${5-}" to2="${6-}" out failed
  # ONLY=<words>: run only the breaks whose description holds them
  if [ -n "${ONLY-}" ] && [[ "$what" != *"$ONLY"* ]]; then return; fi
  if ! once "$src" "$from" || { [ -n "$from2" ] && ! once "$src" "$from2"; }; then
    echo "NOT RUN  $what (the text to break is not there exactly once)"; missed=$((missed+1)); return
  fi
  FROM="$from" TO="$to" perl -0pi -e 's/\Q$ENV{FROM}\E/$ENV{TO}/' "$src"
  [ -n "$from2" ] && FROM="$from2" TO="$to2" perl -0pi -e 's/\Q$ENV{FROM}\E/$ENV{TO}/' "$src"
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

breaks 'a text goes along' $L0079 \
  '                when g.shape ~ '\''^(account:(money|quantity|boundary)|location|choice:.+|flag|amount|date)$'\'' then null' \
  '                when true then null'
breaks 'what changes from a date goes along' $L0079 \
  '                when g.from_a_date then '\''it changes from a date: this business gives its own, with the first day'\''' \
  '                when false then '\'''\'''
breaks 'the word of the pack is not heard' $L0079 \
  '           case when g.in_profile is false then '\''its pack says that it is each business'\'''\''s own'\''' \
  '           case when false then '\'''\'''
breaks 'the values are set before what they name is made' $L \
  '        steps.sort_by_key(|step| step.kind == "setting_value");' \
  '        steps.sort_by_key(|step| step.kind != "setting_value");'
breaks 'what was left out is not said when it is applied' $F \
  '        .filter(|code| !given.iter().any(|there| there["code"] == code.as_str()))' \
  '        .filter(|code| code.is_empty())'
breaks 'what was given is asked for again' $F \
  '        .filter(|code| !given.iter().any(|there| there["code"] == code.as_str()))' \
  '        .filter(|code| given.is_empty() || !code.is_empty())'
breaks 'a pack'\''s calculation stays when it goes' $L \
  '        "calculation" => ("calculation.retire", serde_json::json!({"code": code})),' \
  '        "no calculation" => ("calculation.retire", serde_json::json!({"code": code})),'
breaks 'a calculation of the business does not hold the pack'\''s field' $K \
  '   where c.business_id = b.id and c.valid_to is null and c.record_type = of_type and c.fields ? name' \
  '   where false'
breaks 'a profile carries what names a retired field' $K \
  '   where f.business_id = foundation.current_business() and f.status <> '\''active'\''' \
  '   where false'

if run_tests | grep -qE '^(FAIL |NOBUILD|error: could not compile)'; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks: $caught caught, $missed missed or not run"
[ "$missed" -eq 0 ] && exit 1 || exit 2
