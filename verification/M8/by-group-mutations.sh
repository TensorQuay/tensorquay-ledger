#!/usr/bin/env bash
# A command taken away from a role that holds its group (milestone M8), tested: each line below breaks, on purpose, a promise of it.
# It is refused, with the group and the commands that do it; taking away nothing says so. Every break must make at least one of the
# tests named in run_tests fail. The files are restored after each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the files it changes:
#   verification/M8/by-group-mutations.sh
# or only the breaks whose description holds some words:
#   ONLY="everything" verification/M8/by-group-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
[ -f "$root/.dev/local.env" ] && . "$root/.dev/local.env"
A=crates/ledger-gate/src/handlers/access.rs
P=crates/ledger-control/src/permissions.rs
T=crates/tql/src/main.rs
files="$A $P $T"
for f in $files; do
  if ! git ls-files --error-unmatch -- "$f" >/dev/null 2>&1; then echo "$f is not known to git: stage it first" >&2; exit 64; fi
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
# a break that does not build proves nothing: it is counted as missed (the module's migrations are built into it)
# not `cargo test -q`: it prints no "test <name> ... FAILED" line (found in M5, task 1)
run_tests() {
  if ! scripts/capped cargo test -q -p ledger-gate --test roles --test installer --no-run >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p tql --test tql --no-run >/dev/null 2>&1; then
    echo "NOBUILD"; return
  fi
  { scripts/capped cargo test -p ledger-gate --test roles --test installer --no-fail-fast 2>&1
    scripts/capped cargo test -p tql --test tql instead --no-fail-fast 2>&1; } \
    | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
}
missed=0; caught=0; matched=0
once() { # the text is in the file exactly once (it may span lines)
  [ "$(FROM="$2" perl -0ne 'print scalar(() = /\Q$ENV{FROM}\E/g)' "$1")" = 1 ]
}
# description, file, the text as it is, the text broken; and for a break in two places, the second text as it is and
# broken
breaks() {
  local what="$1" src="$2" from="$3" to="$4" from2="${5-}" to2="${6-}" out failed
  # ONLY=<words>: run only the breaks whose description holds them
  if [ -n "${ONLY-}" ] && [[ "$what" != *"$ONLY"* ]]; then return; fi
  matched=$((matched+1))
  if ! once "$src" "$from" || { [ -n "$from2" ] && ! once "$src" "$from2"; }; then
    echo "NOT RUN  $what (the text to break is not there exactly once)"; missed=$((missed+1)); return
  fi
  FROM="$from" TO="$to" perl -0pi -e 's/\Q$ENV{FROM}\E/$ENV{TO}/' "$src"
  [ -n "$from2" ] && FROM="$from2" TO="$to2" perl -0pi -e 's/\Q$ENV{FROM}\E/$ENV{TO}/' "$src"
  if git diff --quiet -- "$src"; then echo "NOT RUN  $what (the break changed nothing)"; missed=$((missed+1)); return; fi
  out="$(run_tests)"
  restore
  if grep -qE '^(NOBUILD|error: could not compile)' <<<"$out"; then echo "NOT RUN  $what (the broken code does not build)"; missed=$((missed+1)); return; fi
  failed="$(printf '%s\n' "$out" | grep -E '^FAIL ' | sed -E 's/^FAIL +//' | sort -u)"
  if [ -n "$failed" ]; then
    caught=$((caught+1)); echo "CAUGHT   $what: $(printf '%s\n' "$failed" | wc -l) test(s) fail"; printf '%s\n' "$failed" | sed 's/^/           /'
  else
    missed=$((missed+1)); echo "MISSED   $what: no test fails"
  fi
}

breaks 'a command held by its group goes in silence' $A \
  'if removed && !asked_by_installer(step.tx).await? {' \
  'if removed && !removed {'
breaks 'a permission beside its group is refused' $A \
  'if had_its_own {' \
  'if had_its_own && resource.is_empty() {'
breaks 'what the group still gives is not said' $A \
  '.extend(still_by_group(&mut step, inputs, &held, there).await?);' \
  '.extend(still_by_group(&mut step, inputs, &held, there).await?.filter(Value::is_null));'
breaks 'a pack'\''s own step is refused' $A \
  'if removed && !asked_by_installer(step.tx).await? {' \
  'if removed {'
breaks 'everything is not looked at' $A \
  '|| *held == "group:*")' \
  '|| *held == "group:none")'
breaks 'a group is not looked at' $A \
  'Some(("group", group)) if group != "*" => group,' \
  'Some(("group", group)) if group == "*" => group,'
breaks 'the way gives the command again' $A \
  '*of == group && one != resource' \
  '*of == group && one != role'
breaks 'the way loses the limits' $P \
  '[("limits", "limits"), ("allowed-inputs", "allowed_inputs")]' \
  '[("allowed-inputs", "allowed_inputs")]'
breaks 'the way widens the scope' $P \
  'right.get("scope").and_then' \
  'right.get("scope_kind").and_then'
breaks 'the way ends with the group, not with the command' $A \
  'for gone in [by, resource] {' \
  'for gone in [by] {'
breaks 'a limit in money stands where no money moves' $A \
  'limits.retain(|name, _| name != "amount_minor" && name != "currency");' \
  'limits.retain(|name, _| !name.is_empty());'
breaks 'the way from everything forgets the classes' $A \
  'others.extend(CLASSES.map(|class| format!("class:{class}")));' \
  'others.extend(CLASSES.map(|_| "class:cost".to_string()));'
breaks 'the way from everything forgets the rest of the group' $A \
  '(by == its_group || !has(&its_group))' \
  '(by == its_group || has(&its_group))'
breaks 'the way writes over what the role has by itself' $A \
  'others.into_iter().partition(|one| has(one));' \
  'others.into_iter().partition(|one| has(one) && one.is_empty());'
breaks 'what the role has by itself is not named' $A \
  'let own = if stays.is_empty() {' \
  'let own = if stays.len() < 9 {'
breaks 'the way warns of its own last command' $A \
  'if removed && !there && !gone_with_its_group(&mut step, role, resource).await? {' \
  'if removed && !there {'
breaks 'nothing taken away is not said' $A \
  'let known = catalogue.command(name).is_some() || catalogue.read(name).is_some();' \
  'let known = !name.is_empty();'
breaks 'another role is not named' $A \
  '.filter(|(_, _, held)| gives(held))' \
  '.filter(|(_, _, held)| gives(held) && held.is_empty())'
breaks 'another role is named for what it doesn'\''t give' $A \
  '.filter(|(_, _, held)| gives(held))' \
  '.filter(|(_, _, held)| gives(held) || !held.is_empty())'
breaks 'a terminal shows no commands' $T \
  'shown.push_str(&to_run(instead));' \
  'let _ = to_run(instead);'
breaks 'a terminal shows a warning'\''s commands as data' $T \
  '(Some(message), Some(instead)) => {' \
  '(Some(message), Some(instead)) if message.is_empty() => {'
breaks 'a limit that reaches less than its group is not said' $A \
  'if narrows("limits") && its && !ours {' \
  'if narrows("limits") && its && ours {'
breaks 'one that reaches every shop is not said' $A \
  'if ours && !its {' \
  'if ours && its {'
breaks 'what the group lifts is not said' $A \
  'let narrows = |name: &str| {' \
  'let narrows = |name: &str| name.is_empty() && {'
breaks 'what the group has too is warned of' $A \
  '&& whole[name].is_null()' \
  '&& !whole["scope"].is_null()'

[ "$matched" -gt 0 ] || { echo "no break holds ONLY=$ONLY" >&2; exit 64; }
if run_tests | grep -qE '^(FAIL |NOBUILD|error: could not compile)'; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks: $caught caught, $missed missed or not run"
[ "$missed" -eq 0 ] && exit 1 || exit 2
