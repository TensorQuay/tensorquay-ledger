#!/usr/bin/env bash
# A request keeps every rule that held it, and runs only for actors who are active (milestone M8), tested: each line
# below breaks, on purpose, a promise of it. Two approval rules make one request that one approval settles; a rule that
# begins to hold since is added, and the request waits still; a disabled agent's request, or one for a disabled person,
# is not run; an effect the gate does not know holds. Every break must make at least one of the tests named in
# run_tests fail. The files are restored after each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the files it changes:
#   verification/M8/fix-held-by-two-mutations.sh
# or only the breaks whose description matches a pattern (grep -E):
#   ONLY="disabled" verification/M8/fix-held-by-two-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
[ -f "$root/.dev/local.env" ] && . "$root/.dev/local.env"
K=migrations/0074_every_rule_that_held.sql
R=crates/ledger-control/src/rules.rs
G=crates/ledger-gate/src/lib.rs
A=crates/ledger-gate/src/handlers/access.rs
D=crates/ledger-gate/src/describe.rs
files="$K $R $G $A $D"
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
     || ! scripts/capped cargo test -q -p ledger-gate --test approvals --no-run >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p ledgerd --test approval_page --test sales --no-run >/dev/null 2>&1; then
    echo "NOBUILD"; return
  fi
  { scripts/capped cargo test -p ledger-control --lib --no-fail-fast 2>&1
    scripts/capped cargo test -p ledger-gate --test approvals --no-fail-fast 2>&1
    scripts/capped cargo test -p ledgerd --test approval_page --test sales --no-fail-fast 2>&1; } \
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
  # ONLY=<pattern>: run only the breaks whose description matches it (grep -E)
  if [ -n "${ONLY-}" ] && ! printf '%s\n' "$what" | grep -qE -- "$ONLY"; then return; fi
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

breaks 'the first rule only is kept' $G \
  'let codes: Vec<&Value> = holding.iter().map(|rule| &rule["code"]).collect();' \
  'let codes: Vec<&Value> = holding.iter().take(1).map(|rule| &rule["code"]).collect();'
breaks 'an approval sets aside no threshold' $K \
  '       and not coalesce(facts -> '\''except'\'' ? x.code, false)' \
  '       and true'
breaks 'an approval sets aside no expression' $G \
  '.filter(|rule| !except.iter().any(|code| rule["code"] == json!(code))),' \
  '.filter(|rule| except.is_empty() || rule["code"].is_string()),'
breaks 'a rule that holds since closes the request' $G \
  '            Err(error) if error.code == ErrorCode::NeedsApproval => {' \
  '            Err(error) if false && error.code == ErrorCode::NeedsApproval => {'
breaks 'the rules found are not added' $K \
  '                                   where r <> all (p.rules) order by n)' \
  '                                   where false order by n)'
breaks 'the longest of the waits' $K \
  '            select pg_catalog.min(coalesce(w.wait::interval, interval '\''7 days'\''))' \
  '            select pg_catalog.max(coalesce(w.wait::interval, interval '\''7 days'\''))'
breaks 'a disabled proposer'\''s request runs' $K \
  '           '\''active'\'', a.status = '\''active'\'' and coalesce(x.status, '\''active'\'') = '\''active'\'',' \
  '           '\''active'\'', coalesce(x.status, '\''active'\'') = '\''active'\'','
breaks 'a request for a disabled person runs' $K \
  '           '\''active'\'', a.status = '\''active'\'' and coalesce(x.status, '\''active'\'') = '\''active'\'',' \
  '           '\''active'\'', a.status = '\''active'\'','
breaks 'nobody asks whether they are active' $G \
  '            if asked["active"] != json!(true) {' \
  '            if false && asked["active"] != json!(true) {'
breaks 'the disabling says nothing of what waits' $A \
  '            result["requests_waiting"] = json!(waiting);' \
  '            result["requests_waiting"] = json!(waiting * 0);'
breaks 'an unknown effect is no rule' $R \
  '    !matches!(effect, "refuse" | "warn" | "follow-up")' \
  '    effect == "approval"'
breaks 'an unknown effect is worded as a warning' $R \
  '        _ => "needs approval",' \
  '        _ => "is warned of",'
breaks 'business.describe leaves out what it does not know' $D \
  'rules::holds(rule["effect"].as_str().unwrap_or_default())' \
  'rule["effect"] == json!("approval")'
breaks 'nobody takes back their own request' $G \
  '        if decision == Decision::Reject && self.made_request(principal, number).await? {' \
  '        if false {'
breaks 'whose request it is may approve it too' $G \
  '        if alone && let Some(other) = self.another_could(number, asked, others).await? {' \
  '        if alone && number.is_empty() && let Some(other) = self.another_could(number, asked, others).await? {'
breaks 'a withdrawal is recorded as a decision' $G \
  '            result["withdrawn_by"] = json!(principal.actor);' \
  '            result["status"] = json!("rejected");'
breaks 'who may not decide may not take back their own' $G \
  '            Some(number) if handler.decision() == Some(Decision::Reject) => {' \
  '            Some(number) if number.is_empty() => {'
breaks 'the page approves what it did not show' $G \
  '        if approve && !read_all {' \
  '        if false {'
breaks 'the page shown again gives the first answer for ever' $G \
  '        let key = format!("page-{}-{decision}-{rules_shown}", session.id);' \
  '        let key = format!("page-{}-{decision}", session.id);'
breaks 'a session that was told of a new rule may not reject' $G \
  '        if kept == "other" && waits.is_none() {' \
  '        if kept == "other" {'
breaks 'the wrong one is named as gone' $K \
  '           '\''gone'\'', case when a.status <> '\''active'\'' then a.code when x.status <> '\''active'\'' then x.code end,' \
  '           '\''gone'\'', coalesce(x.code, a.code),'

if run_tests | grep -qE '^(FAIL |NOBUILD|error: could not compile)'; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks: $caught caught, $missed missed or not run"
[ $((caught+missed)) -gt 0 ] || { echo "no break matches: nothing is proved"; exit 2; }
[ "$missed" -eq 0 ] && exit 1 || exit 2
