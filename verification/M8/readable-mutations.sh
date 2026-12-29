#!/usr/bin/env bash
# The tests of a rule's sentence and of a role granted without a unit tested: each line below breaks, on purpose, one promise (a
# sentence stands first where a rule is told, goes when the rule is set again without it, never hides why a rule could not be
# judged; days read as days; a grant that works nowhere says so). Every break must make at least one test fail. The files are
# restored after each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the files it changes:
#   verification/M8/readable-mutations.sh
# or only the breaks whose description matches a pattern: ONLY="the page" verification/M8/readable-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
[ -f "$root/.dev/local.env" ] && . "$root/.dev/local.env"
R=crates/ledger-control/src/rules.rs
X=crates/ledger-control/src/expressions.rs
E=crates/ledger-expr/src/lib.rs
K=crates/ledger-expr/src/check.rs
G=crates/ledger-gate/src/lib.rs
W=crates/ledger-gate/src/waiting.rs
A=crates/ledger-gate/src/handlers/access.rs
P=crates/ledgerd/src/page.rs
B=crates/ledger-gate/src/handlers/approvals.rs
S=packs/domain/sales-1.3.toml
files="$R $X $E $K $G $W $A $P $B $S"
for f in $files; do
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
run_tests() {
  if ! scripts/capped cargo test -q -p ledger-expr --test types --no-run >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p ledger-gate --test expression_rules --test rule_sentences --no-run >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p ledgerd --test pack_rule_words --test approval_page --no-run >/dev/null 2>&1 ||
     ! scripts/capped cargo build -q -p tql -p ledgerd >/dev/null 2>&1; then echo "NOBUILD"; return; fi
  { scripts/capped cargo test -p ledger-expr --test types --no-fail-fast
    scripts/capped cargo test -p ledger-gate --test rule_sentences --test expression_rules --no-fail-fast
    scripts/capped cargo test -p ledgerd --test pack_rule_words --no-fail-fast
    scripts/capped cargo test -p ledgerd --test approval_page the_page_says_the_rules_sentence
  } 2>&1 | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
}
missed=0; caught=0; matched=0
breaks() { # description, file, the text as it is (one line), the text broken
  local what="$1" src="$2" from="$3" to="$4" out failed
  if [ -n "${ONLY-}" ] && ! grep -qE -- "$ONLY" <<<"$what"; then return; fi
  matched=$((matched+1))
  if [ "$(grep -cF -- "$from" "$src")" != 1 ]; then echo "NOT RUN  $what (the text to break is not there exactly once)"; missed=$((missed+1)); return; fi
  FROM="$from" TO="$to" perl -0pi -e 's/\Q$ENV{FROM}\E/$ENV{TO}/' "$src"
  if git diff --quiet -- "$src"; then echo "NOT RUN  $what (the break changed nothing)"; missed=$((missed+1)); return; fi
  out="$(run_tests)"
  restore
  if grep -qE '^(NOBUILD|error: could not compile)' <<<"$out"; then echo "NOT RUN  $what (the broken code does not build)"; missed=$((missed+1)); return; fi
  failed="$(grep -E '^FAIL ' <<<"$out" | sed -E 's/^FAIL +//' | sort -u)"
  if [ -n "$failed" ]; then
    caught=$((caught+1)); echo "CAUGHT   $what: $(wc -l <<<"$failed") test(s) fail"; sed 's/^/           /' <<<"$failed"
  else
    missed=$((missed+1)); echo "MISSED   $what: no test fails"
  fi
}

breaks "the old sentence kept after a change (a rule set again without words)" $G \
  "where x.business_id = \$1::uuid and x.retired_event_id is null and x.code = any (\$2) \\" \
  "where x.business_id = \$1::uuid and x.code = any (\$2) \\"
breaks "the held answer without the sentence" $G \
  '        let judged = self.with_sentences(&mut tx, judged).await?;' \
  '        let _ = self.with_sentences(&mut tx, judged.clone()).await?;'
breaks "the rule list without the sentence" $G \
  "'condition', x.condition ->> 'text', 'sentence', (select v.inputs ->> 'words' from" \
  "'condition', x.condition ->> 'text', 'sentence', (select v.inputs ->> 'no' from"
breaks "what a rule really does left out of the list" $G \
  'rule["worked_out"] = json!(rules::worked_out(&rule));' \
  'rule["worked_out"] = json!(rules::words(&rule));'
breaks "a rule that could not be judged hidden by its sentence" $G \
  '                && rule["unjudged"] != true' \
  '                && rule["unjudged"] != json!("no")'
breaks "a request's rule told without its sentence" $W \
  '        said["sentence"] = json!(sentence);' \
  '        said["told"] = json!(sentence);'
breaks "approval get without the words of its rules" $B \
  '            said["held_by"] = gate.rules_told(&said["rules"]).await;' \
  '            said["held_by"] = said["rules"].clone();'
breaks "the sentence left out on the page" $P \
  'if let Some(sentence) = rule["sentence"].as_str() {' \
  'if let Some(sentence) = rule["no"].as_str() {'
breaks "what the rule does left out on the page" $P \
  '                    escaped(rule["worked_out"].as_str().unwrap_or_default()),' \
  '                    escaped(rule["no"].as_str().unwrap_or_default()),'
breaks "what the rule does left out of a request" $W \
  '        said["worked_out"] = rule["worked_out"].clone();' \
  '        let _ = &rule;'
breaks "a sentence of any length" $R \
  '    if long > MOST_WORDS {' \
  '    if long > MOST_WORDS * 9 {'
breaks "a sentence counted in bytes" $R \
  '    let long = words.chars().count();' \
  '    let long = words.len();'
breaks "a sentence of two lines" $R \
  '    if words.chars().any(|c| c.is_control() || hidden(c)) {' \
  '    if words.chars().any(hidden) {'
breaks "a sentence that turns the direction of writing" $R \
  '    if words.chars().any(|c| c.is_control() || hidden(c)) {' \
  '    let _ = hidden; if words.chars().any(char::is_control) {'
breaks "a sentence that ends its own quotation marks" $R \
  '    format!("\"{}\"", sentence.replace('"'"'"'"'"', "'"'"'"))' \
  '    format!("\"{sentence}\"")'
breaks "a day under another day" $K \
  '                if a.ty == Type::Date {' \
  '                if a.ty == Type::Date && ordered && op == Op::Gt {'
breaks "true for always" $E \
  '        Kind::Bool(true) => String::from("always"),' \
  '        Kind::Bool(true) => String::from("true"),'
breaks "a figure of a pack's sentence that is not its condition's" $S \
  'words = "a refund that pays out more than 150.00"' \
  'words = "a refund that pays out more than 200.00"'
breaks "a pack's rule without its sentence" $S \
  'words = "a sale of an earlier day"' \
  '# no words'
breaks "a grant that works nowhere says nothing" $A \
  '"select control.grant_role($1)").warning_by(NO_UNIT)' \
  '"select control.grant_role($1)")'
breaks "a grant that needs no unit is warned of" $A \
  'select case when scoped.inside > 0 and' \
  'select case when scoped.inside >= 0 and'
breaks "a closed or unsaid unit list" $A \
  "'units', (select jsonb_agg(s.code order by s.path) from shown s)," \
  "'units', null,"

echo
[ "$matched" -gt 0 ] || { echo "no break matches ONLY=$ONLY" >&2; exit 64; }
if run_tests | grep -qE '^(FAIL |NOBUILD|error: could not compile)'; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks: $caught caught, $missed missed or not run"
[ "$missed" = 0 ] && exit 1 || exit 2
