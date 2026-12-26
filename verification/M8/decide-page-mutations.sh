#!/usr/bin/env bash
# Whoever decides on the approval page reads first what a request comes to, in a person's words, and sees only the buttons that
# work for them (milestone M8), tested: each line below breaks, on purpose, a promise of it. Every break must make at least one of
# the tests named in run_tests fail. The files are restored after each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the files it changes:
#   verification/M8/decide-page-mutations.sh
# or only the breaks whose description holds some words:
#   ONLY="button" verification/M8/decide-page-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
[ -f "$root/.dev/local.env" ] && . "$root/.dev/local.env"
P=crates/ledgerd/src/page.rs
G=crates/ledger-gate/src/lib.rs
S=crates/ledger-gate/src/said.rs
files="$P $G $S"
for f in $files; do
  if ! git ls-files --error-unmatch -- "$f" >/dev/null 2>&1; then echo "$f is not known to git: stage it first" >&2; exit 64; fi
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
# a break that does not build proves nothing: it is counted as missed (the module's migrations are built into it)
# not `cargo test -q`: it prints no "test <name> ... FAILED" line (found in M5, task 1)
run_tests() {
  if ! scripts/capped cargo build -q -p ledgerd -p tql >/dev/null 2>&1 || ! scripts/capped cargo test -q -p ledger-gate --lib --no-run >/dev/null 2>&1 \
    || ! scripts/capped cargo test -q -p ledgerd --bin ledgerd --test approval_page --no-run >/dev/null 2>&1; then
    echo "NOBUILD"; return
  fi
  { scripts/capped cargo test -p ledger-gate --lib --no-fail-fast said::
    scripts/capped cargo test -p ledgerd --bin ledgerd --no-fail-fast page::
    scripts/capped cargo test -p ledgerd --test approval_page --no-fail-fast; } 2>&1 \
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

breaks 'what it comes to is not said' $P \
  '        format!("<p class=\"lead\"><b>{}</b></p>{then}", escaped(glance))' \
  '        format!("<!-- {} -->{then}", escaped(glance).len())'
breaks 'the discount on the whole is left out of the share' $S \
  'sum::<i128>() + money(inputs.get("order_discount"))?;' \
  'sum::<i128>();'
breaks 'a share of all where something is left' $S \
  '        100 if part < whole => "over 99 %".to_string(),' \
  '        100 if false => "over 99 %".to_string(),'
breaks 'a figure though goods come back' $S \
  '    if inputs.contains_key("returns") || inputs.contains_key("of") {' \
  '    if inputs.contains_key("returns") {'
breaks 'what goods cost stands on the page of a loss' $G \
  '            && handler.moves() == handlers::Moves::Document' \
  '            && handler.moves() != handlers::Moves::Nothing'
breaks 'the name of the customer is not read' $S \
  '            shown["said"][name] = json!({"$name": called});' \
  '            let _ = called;'
breaks 'a name read and not kept as read' $S \
  "sqlx::query(\"select control.log_read(\$1, 'personal')\")" \
  "sqlx::query(\"select \$1::text\")"
breaks 'each amount stands there twice' $P \
  '                .map_or(String::new(), |share| format!(" ({} off)", escaped(share)))' \
  '                .map_or(shown(value, &Value::Null, false), |share| format!(" ({} off) {}", escaped(share), shown(value, &Value::Null, false)))'
breaks 'the names of a program over the lines' $P \
  '                    escaped(&head(column))' \
  '                    escaped(column)'
breaks 'what was sent is left out' $P \
  '    body.push_str(&as_sent(request));' \
  '    let _ = as_sent(request);'
breaks 'a button that is refused' $P \
  '        let approve = if may["approve"] == true {' \
  '        let approve = if true {'
breaks 'the one who asked is told to reject' $P \
  '"Take it back"' \
  '"Reject"'
breaks 'somebody who can no longer approve is named' $G \
  'if self.decides(&one, number).await? == Some(true) {' \
  'if self.decides(&one, number).await?.is_some() {'
breaks 'an agent'\''s words are not marked' $P \
  '    body.push_str(&if for_whom.is_empty() {' \
  '    body.push_str(&if true {'
breaks 'one that is closed is said to wait still' $P \
  '        Ok(PageView::Request(shown)) if shown["status"] == "refused" => shown,' \
  '        Ok(PageView::Request(shown)) if shown["status"] == "gone" => shown,'
breaks 'the first press ends the key' $P \
  '    if field(&body, "sure").as_deref() != Some("yes") {' \
  '    if false {'
breaks 'what stops with one'\''s own key is not said' $P \
  '    let stops = if own(key) {' \
  '    let stops = if false {'
breaks 'one form makes a key each time it is sent' $G \
  '        let key = format!("connect-{}-{once}", session.id);' \
  '        let key = format!("connect-{}-{}", session.id, &ledger_control::signin::token()[..32]);'
breaks 'the second answer of a form shows an empty key' $P \
  '            if reply.is_ok() && reply.is_replayed() {' \
  '            if false {'
breaks 'one of two agents is chosen for them' $P \
  '<option value=\"\">Choose one</option>{choices}</select>"' \
  '{choices}</select>"'

breaks 'past its time a request says that nobody may approve it' $P \
  '    if text("status") == "pending" && request["may"].is_null() {' \
  '    if text("status") == "never" {'

breaks 'tax on top is not said' $S \
  '    let tax = if added && total > goods.before - goods.off + goods.shipping {' \
  '    let tax = if false {'
breaks 'tax is said where none was added' $S \
  '    let tax = if added && total > goods.before - goods.off + goods.shipping {' \
  '    let tax = if added {'

breaks 'the line with the most off is the one with the largest amount' $S \
  '            if one.1.1 * most.1.0 > most.1.1 * one.1.0 {' \
  '            if one.1.1 > most.1.1 {'
breaks 'a line is named where all are alike' $S \
  '    if off * goods.before <= goods.off * value {' \
  '    if false {'
breaks 'the line with the most off is not shown' $P \
  '    if let Some(line) = request["most_off"].as_str() {' \
  '    if let Some(line) = request["never"].as_str() {'
breaks 'a yes is said as the program says it' $P \
  '        Value::Bool(yes) if in_words =>' \
  '        Value::Bool(yes) if false =>'
breaks 'a refund reads as money that comes in' $S \
  '        if shown["command"] == "refund.record" {' \
  '        if false {'

breaks 'what becomes of the books stands on the page again' $P \
  "        escaped(summary.split(':').next().unwrap_or_default())" \
  '        escaped(&summary)'
breaks 'the day is told twice' $P \
  '                .filter(|_| name != "effective_at")' \
  '                .filter(|_| true)'
breaks 'the gate'\''s own hold is told in another form' $G \
  '            if let Some(reason) = rule["code"].as_str().and_then(rules::own_reason) {' \
  '            if let Some(reason) = rule["never"].as_str().and_then(rules::own_reason) {'
breaks 'a key that was never used was last used never' $P \
  '            None => "never used".to_string(),' \
  '            None => "last used never".to_string(),'
breaks 'the hour of the last use is told as its minute' $G \
  'FMDD FMMonth YYYY, \"after\" HH24:MI' \
  'FMDD FMMonth YYYY, HH24:MI'

breaks 'what the ledger knows beside the inputs is not told' $P \
  '    for known in request["known"].as_array().into_iter().flatten() {' \
  '    for known in request["never"].as_array().into_iter().flatten() {'

breaks 'shipping stands in the total and is not named' $S \
  '        Some(shipping) if goods.shipping > 0 => format!(", {shipping} for shipping"),' \
  '        Some(shipping) if goods.shipping < 0 => format!(", {shipping} for shipping"),'
breaks 'shipping is taken for tax' $S \
  '    let tax = if added && total > goods.before - goods.off + goods.shipping {' \
  '    let tax = if added && total > goods.before - goods.off {'

[ "$matched" -gt 0 ] || { echo "no break holds ONLY=$ONLY" >&2; exit 64; }
if run_tests | grep -qE '^(FAIL |NOBUILD|error: could not compile)'; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks: $caught caught, $missed missed or not run"
[ "$missed" -eq 0 ] && exit 1 || exit 2
