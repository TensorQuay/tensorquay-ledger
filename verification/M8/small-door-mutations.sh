#!/usr/bin/env bash
# The small door for agents (milestone M8, task T14a), tested: each line below breaks a promise of it, on purpose. Every
# break must make at least one of the tests named in run_tests fail. The files are restored after each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the files it changes:
#   verification/M8/small-door-mutations.sh
# or only the breaks whose description holds some words:
#   ONLY="area" verification/M8/small-door-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
[ -f "$root/.dev/local.env" ] && . "$root/.dev/local.env"
D=crates/ledgerd/src/small_door.rs
V=crates/ledgerd/src/serve.rs
G=crates/ledger-gate/src/describe.rs
C=crates/ledger-gate/src/handlers/access.rs
K=crates/ledger-control/src/lib.rs
files="$D $V $G $C $K"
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
     || ! scripts/capped cargo test -q -p ledger-control --lib --no-run >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p ledgerd --bin ledgerd --test small_door --test mcp --no-run >/dev/null 2>&1; then
    echo "NOBUILD"; return
  fi
  { scripts/capped cargo test -p ledger-control --lib may_run --no-fail-fast 2>&1
    scripts/capped cargo test -p ledgerd --bin ledgerd small_door --no-fail-fast 2>&1
    scripts/capped cargo test -p ledgerd --test small_door --test mcp --no-fail-fast 2>&1; } \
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

breaks 'an agent is listed what only it may use, not its person' $G \
  'Ok(ledger_control::may_run(&holdings, now, principal, &asked))' \
  'Ok(ledger_control::may_run(&holdings, now, &Principal { on_behalf_of: None, ..principal.clone() }, &asked))'
breaks 'everything is listed to everybody' $G \
  'may.remove(&name).or_else(|| {' \
  'may.remove(&name).or_else(|| { let own = own || name.len() < 999;'
breaks 'what only a person does is listed to an agent' $G \
  '&& principal.kind == "agent")' \
  '&& principal.kind == "nobody")'
breaks 'a key made by a person is an agent'\''s too' $C \
  'true // a key is made by a person' \
  'false // a key is made by a person'
breaks 'a key taken back by a person is an agent'\''s too' $C \
  'true // and taken back by one' \
  'false // and taken back by one'
breaks 'what both allow is only what the agent'\''s allows' $K \
  'persons.iter().filter_map(|p| both_allow(own, p)).collect()' \
  'persons.iter().map(|_| (*own).clone()).collect()'
breaks 'an agent that reaches nowhere isn'\''t told' $K \
  'at_shops.peek().is_some() && at_shops.all(' \
  'at_shops.peek().is_none() && at_shops.all('
breaks 'every agent is told that it reaches nowhere' $K \
  'at_shops.all(|reach| reach.units.is_empty())' \
  'at_shops.all(|reach| reach.units.len() < 999)'
breaks 'a recipe reads like a yes' $D \
  'described["yours"] = json!(false);' \
  'described["yours"] = json!(null);'
breaks 'nothing found is told as nothing there' $D \
  'if lines.is_empty() {' \
  'if lines.len() > 9999 {'
breaks 'a name as the other door writes it is not found' $D \
  "find.unwrap_or_default().replace('_', \".\")" \
  'find.unwrap_or_default()'
breaks 'the installer'\''s commands are listed' $G \
  '&& principal.kind != "installer")' \
  '&& principal.kind == "installer")'
breaks 'the service'\''s own work is listed' $G \
  '&& principal.kind != "job")' \
  '&& principal.kind == "job")'
breaks 'taking back one'\''s own request is not listed' $G \
  '.is_some_and(|handler| handler.decision() == Some(Decision::Reject))' \
  '.is_some_and(|handler| handler.decision() == Some(Decision::Reject) && name.is_empty())'
breaks 'the whole door lists all' $V \
  'all.filter(|info| shown.contains(&info.name))' \
  'all.filter(|info| shown.contains(&info.name) || info.name.len() < 999)'
breaks 'the small door has the whole door'\''s tools' $V \
  '"tools/list" if door == Door::Small =>' \
  '"tools/list" if door == Door::Whole && params["x"] == 1 =>'
breaks 'how to begin is not said' $V \
  'if door == Door::Small { crate::small_door::HOW } else { "" }' \
  'if door == Door::Whole { crate::small_door::HOW } else { "" }'
breaks 'a dry run by the small door is done' $D \
  'Ok((inputs, settings))' \
  'Ok((inputs, Settings { dry_run: false, ..settings }))'
breaks 'the key is lost' $D \
  'rest.remove("name");' \
  'rest.remove("name"); if rest.contains_key("key") { rest.insert("key".into(), json!(format!("x-{}", rest["key"]))); }'
breaks 'the reason is lost' $D \
  'rest.remove("inputs");' \
  'rest.remove("inputs"); rest.remove("change_reason");'
breaks 'an input beside inputs is dropped without a word' $D \
  'if let Some(name) = unknown.keys().next() {' \
  'if let Some(name) = unknown.keys().next().filter(|_| false) {'
breaks 'a command that is not there is no guess' $V \
  '&& (!is_named(&service, &ran)' \
  '&& (false'
breaks 'the guess is named by the tool' $V \
  'guess = Some(crate::mcp::tool_name(&ran));' \
  'guess = Some(crate::mcp::tool_name(&name));'
breaks 'an area has a word of another' $D \
  '"consent",' \
  '"consent", "sale",'
breaks 'a new command has no area' $D \
  '            "stockcount",' \
  '            "stockcounts",'
breaks 'the words are not looked for in what it does' $D \
  'format!("{} {}", line["name"], line["does"])' \
  'format!("{}", line["name"])'
breaks 'the find is by capital letters' $D \
  'Ok(Some(text.trim().to_lowercase()).filter(|t| !t.is_empty()))' \
  'Ok(Some(text.trim().to_string()).filter(|t| !t.is_empty()))'
breaks 'an area counts all' $D \
  '.filter(|one| area_of(&one.name) == Some(name))' \
  '.filter(|one| area_of(&one.name).is_some())'
breaks 'only asks isn'\''t said' $D \
  'if one.propose {' \
  'if one.propose && one.only.is_some() {'
breaks 'what is cut off isn'\''t said' $D \
  'if more > 0 {' \
  'if more > 999 {'
breaks 'the other way to write a name isn'\''t taken' $D \
  'info.name == name || tool_name(&info.name) == name' \
  'info.name == name'

if run_tests | grep -qE '^(FAIL |NOBUILD|error: could not compile)'; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks: $caught caught, $missed missed or not run"
[ "$missed" -eq 0 ] && exit 1 || exit 2
