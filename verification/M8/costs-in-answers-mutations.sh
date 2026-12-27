#!/usr/bin/env bash
# What goods cost is told only to who may read costs (milestone M8), tested: each line below breaks a promise of it, on
# purpose. Every break must make at least one of the tests named in run_tests fail. The files are restored after each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the files it changes:
#   verification/M8/costs-in-answers-mutations.sh
# or only the breaks whose description holds some words:
#   ONLY="task" verification/M8/costs-in-answers-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
[ -f "$root/.dev/local.env" ] && . "$root/.dev/local.env"
C=crates/ledger-gate/src/classed.rs
L=crates/ledger-gate/src/lib.rs
N=crates/ledger-control/src/lib.rs
A=crates/ledger-mod-sales/src/lib.rs
S=crates/ledger-mod-stock/src/lib.rs
U=crates/ledger-mod-stock/src/uncosted.rs
P=crates/ledgerd/src/page.rs
files="$C $L $N $A $S $U $P"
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
     || ! scripts/capped cargo build -q -p ledgerd --test costs_in_answers --test shop_from_nothing >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p ledger-gate --lib --no-run >/dev/null 2>&1; then
    echo "NOBUILD"; return
  fi
  { scripts/capped cargo test -p ledger-gate --lib classed --no-fail-fast 2>&1
    scripts/capped cargo test -p ledgerd --test costs_in_answers --no-fail-fast 2>&1
    scripts/capped cargo test -p ledgerd --test shop_from_nothing goods_without_a_cost_are_asked_for --no-fail-fast 2>&1; } \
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

breaks 'an answer leaves whole' $L \
  'if !classed::has_some(self.catalogue(), command, &whole) {' \
  'if true || !classed::has_some(self.catalogue(), command, &whole) {'
breaks 'nobody is told a cost' $L \
  'Ok((holdings, now)) => ledger_control::sight_on(&holdings, now, principal).classes,' \
  'Ok(_) => Default::default(),'
breaks 'an agent is told what it may read itself, whomever it serves' $L \
  'Ok((holdings, now)) => ledger_control::sight_on(&holdings, now, principal).classes,' \
  'Ok((holdings, now)) => ledger_control::sight_on(&holdings, now, &Principal { on_behalf_of: None, ..principal.clone() }).classes,'
breaks 'the value of the stock is told' $C \
  'let mut parts = vec![VALUATION];' \
  'let mut parts: Vec<Classed> = Vec::new();'
breaks 'who approves is answered with the whole of what waited' $C \
  'Some(handler) if handler.decision().is_some() => {' \
  'Some(handler) if false && handler.decision().is_some() => {'
breaks 'a refusal over a limit goes as it is' $C \
  '*error = ledger_control::without_the_amount(error);' \
  'let _ = ledger_control::without_the_amount(error);'
breaks 'a refusal over a limit names the amount in its facts' $N \
  'told.facts.remove("asked");' \
  'let _ = &told;'
breaks 'a refusal over a limit names the amount in its words' $N \
  'told.message = format!("over the limit of {holder}{role}, where the most is {most}");' \
  'let _ = (&holder, &role, &most);'
breaks 'an approval over the approver'\''s own limit names the amount' $C \
  '.is_none_or(|handler| handler.decision().is_some() || handler.moves() == Moves::Written)' \
  '.is_none_or(|handler| handler.moves() == Moves::Written)'
breaks 'the reason kept with a request names the amount' $L \
  'let reason = if rule.as_deref() == Some(ledger_control::LIMIT_AMOUNT)' \
  'let reason = if false && rule.as_deref() == Some(ledger_control::LIMIT_AMOUNT)'
breaks 'the first rule tells the amount it read' $C \
  'error.facts.remove("value");' \
  'let _ = &error;'
breaks 'each rule tells the amount it read' $C \
  'leave_out(&mut rule["facts"], "value");' \
  'let _ = &rule;'
breaks 'only the first rule is looked at' $C \
  '.is_some_and(|rules| rules.iter().any(|rule| read(&rule["facts"])))' \
  '.is_some_and(|rules| rules.is_empty() && read(&error.facts["rules"]))'
breaks 'a task goes as it is' $L \
  '.map(|task| classed::task_for(task.clone(), &classes))' \
  '.map(|task| Some(task.clone()).filter(|_| classes.len() < 999).unwrap_or_default())'
breaks 'a task'\''s sentence names the value' $C \
  'task["sentence"] = Value::from(format!(' \
  'task["words"] = Value::from(format!('
breaks 'a task'\''s subject names the value' $C \
  'if without_its_money(&mut task["subject"]) {' \
  'if without_its_money(&mut task["subject"].clone()) {'
breaks 'an event of the nightly comparison names the value' $C \
  'if event["command"] == RECONCILED && !classes.contains(COST) {' \
  'if false && event["command"] == RECONCILED && !classes.contains(COST) {'
breaks 'an event tells the cost in its answer' $C \
  'leave_out(&mut event["result"], part.path);' \
  'let _ = part.path;'
breaks 'an event tells the cost somebody typed' $C \
  'leave_out(&mut event["inputs"], part.path);' \
  'let _ = part.path;'
breaks 'a request in the events tells the cost somebody typed' $C \
  'Some("approval.request") => &event["result"]["command"],' \
  'Some("approval.request") => &event["command"],'
breaks 'a sale tells its cost' $A \
  '"sale.record" | "invoice.issue" | "quote.accept" | "refund.record" => &["lines.cost_minor"],' \
  '"sale.record" | "invoice.issue" | "quote.accept" | "refund.record" => &[],'
breaks 'an exchange tells the cost of what came back' $A \
  '"exchange.record" => &["lines.cost_minor", "returns.cost_minor"],' \
  '"exchange.record" => &["lines.cost_minor"],'
breaks 'goods received tell the average' $S \
  '                "lines.average_minor",' \
  '                "lines.nothing",'
breaks 'a loss tells its value' $S \
  '"stock.adjust" => &["lines.value_minor", "lines.average_minor"],' \
  '"stock.adjust" => &["lines.average_minor"],'
breaks 'a count tells the value of what is missing' $S \
  '"stockcount.post" => &["lines.value_minor"],' \
  '"stockcount.post" => &[],'
breaks 'opening stock tells what it is worth' $S \
  'OPEN => &["amount_minor", "sold_at_no_cost.missing_minor"],' \
  'OPEN => &["sold_at_no_cost.missing_minor"],'
breaks 'opening stock tells which cost was missing' $S \
  'OPEN => &["amount_minor", "sold_at_no_cost.missing_minor"],' \
  'OPEN => &["amount_minor"],'
breaks 'a warning is not looked at' $C \
  '|| reply.warnings().iter().any(|said| !said[WITHOUT].is_null())' \
  '|| reply.warnings().iter().any(|said| said.is_null())'
breaks 'a warning keeps its words' $C \
  'said.insert("message".into(), without["message"].clone());' \
  'let _ = &without;'
breaks 'a warning keeps its figure' $U \
  '"fields": ["missing_minor"]' \
  '"fields": []'
breaks 'describe doesn'\''t say what is left out' $L \
  'described["left_out"] = json!(left_out);' \
  'let _ = json!(left_out);'
breaks 'the page after a decision names a cost' $P \
  'if approve { "Approved" } else { "Rejected" },' \
  'if approve { "Approved, 26.37" } else { "Rejected" },'

if run_tests | grep -qE '^(FAIL |NOBUILD|error: could not compile)'; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks: $caught caught, $missed missed or not run"
[ "$missed" -eq 0 ] && exit 1 || exit 2
