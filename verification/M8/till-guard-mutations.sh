#!/usr/bin/env bash
# What the business gives away is judged (milestone M8, sales 1.4), tested: each line below breaks a promise of it, on
# purpose. Every break must make at least one of the tests named in run_tests fail. The files are restored after each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the files it changes:
#   verification/M8/till-guard-mutations.sh
# or only the breaks whose description holds some words:
#   ONLY="an exchange" verification/M8/till-guard-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
[ -f "$root/.dev/local.env" ] && . "$root/.dev/local.env"
K=crates/ledger-mod-sales/migrations/0008_till_guard.sql
P=packs/domain/sales-1.4.toml
A=crates/ledger-mod-sales/src/lib.rs
J=crates/ledger-gate/src/handlers/journal.rs
C=crates/ledger-gate/src/classed.rs
L=crates/ledger-gate/src/lib.rs
M=crates/ledger-gate/src/module.rs
S=crates/ledger-gate/src/said.rs
N=crates/ledger-control/src/lib.rs
files="$K $P $A $J $C $L $M $S $N"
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
     || ! scripts/capped cargo build -q -p ledgerd --test till_guard >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p ledger-gate --test modules --no-run >/dev/null 2>&1; then
    echo "NOBUILD"; return
  fi
  { scripts/capped cargo test -p ledgerd --test till_guard --no-fail-fast 2>&1
    scripts/capped cargo test -p ledger-gate --test modules a_fact_is_named_once --no-fail-fast 2>&1; } \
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

breaks 'what was credited is not counted' $K \
  'select coalesce((select pg_catalog.sum(r.total_minor) from refunded r), 0)' \
  'select coalesce((select pg_catalog.sum(w.amount) from refunded r cross join lateral mod_sales.ways_of(r.id, true) w), 0)'
breaks 'what an exchange paid back is not counted' $K \
  '           + coalesce((select pg_catalog.sum(-x.difference) from exchanged x where x.difference < 0), 0),' \
  '           + 0,'
breaks 'an exchange begins a new paper' $K \
  'b.id and k.from_document_id = up.id and k.kind = '\''exchange_of'\''' \
  'b.id and k.from_document_id = up.id and k.kind = '\''none'\'''
breaks 'what was exchanged further is not looked at' $K \
  'b.id and k.to_document_id = down.id and k.kind = '\''exchange_of'\''' \
  'b.id and k.to_document_id = down.id and k.kind = '\''none'\'''
breaks 'a refund undone still counts' $K \
  'r.id = k.from_document_id and r.status = '\''posted'\''' \
  'r.id = k.from_document_id'
breaks 'a payment undone still counts as a way in' $K \
  'p.id = k.from_document_id and p.status = '\''posted'\''' \
  'p.id = k.from_document_id'
breaks 'an invoice came in by no way' $K \
  'k.kind = '\''payment_for'\''' \
  'k.kind = '\''none'\'''
breaks 'the difference paid at an exchange is no way in' $K \
  'select x.account_id, x.difference from exchanged x where x.difference > 0' \
  'select x.account_id, x.difference from exchanged x where false'
breaks 'the difference paid back at an exchange went no way' $K \
  'select x.account_id, -x.difference from exchanged x where x.difference < 0' \
  'select x.account_id, -x.difference from exchanged x where false'
breaks 'a line of the sale that is no money counts as a way it was paid' $K \
  'where a.business_id = l.business_id and a.cost_account_id = l.account_id)' \
  'where false)'
breaks 'all ways are one' $K \
  'on c.account_id = g.account_id), 0)' \
  'on true), 0)'
breaks 'goods that stayed away are not asked for' $K \
  'e.document_id = r.id and e.kind = '\''quantity'\'')), 0)' \
  'e.document_id = r.id)), 0)'
breaks 'a gain on one line hides the loss on another' $K \
  'select coalesce(pg_catalog.sum(greatest(l.cost_minor - (l.total_minor - coalesce(l.tax_minor, 0)), 0)), 0)::bigint' \
  'select greatest(coalesce(pg_catalog.sum(l.cost_minor - (l.total_minor - coalesce(l.tax_minor, 0))), 0), 0)::bigint'
breaks 'the tax counts as earned' $K \
  '(l.total_minor - coalesce(l.tax_minor, 0))' \
  '(l.total_minor)'
breaks 'goods nobody knows the cost of count as a loss' $K \
  'greatest(l.cost_minor - (' \
  'greatest(coalesce(nullif(l.cost_minor, 0), l.total_minor + 1) - ('
breaks 'a void gives nothing back' $K \
  'jsonb_build_object('\''given_back'\'', kernel.sale_money(paper.total_minor))' \
  'jsonb_build_object('\''given_back'\'', '\''0.00'\'')'
breaks 'an exchange is judged by the sale it takes back' $K \
  'd.number = answer ->> '\''sale'\''' \
  'd.number = answer ->> '\''of'\'''
breaks 'a refund has no bound' $P \
  'condition = "given_back > 150.00" # a refund' \
  'condition = "given_back > 1500.00" # a refund'
breaks 'an exchange has no bound' $P \
  'condition = "given_back > 150.00" # an exchange' \
  'condition = "given_back > 1500.00" # an exchange'
breaks 'a void has no bound' $P \
  'condition = "given_back > 150.00" # a void' \
  'condition = "given_back > 1500.00" # a void'
breaks 'goods may stay away unasked' $P \
  'condition = "goods_not_back > 20.00" # goods not back' \
  'condition = "goods_not_back > 2000.00" # goods not back'
breaks 'a refund may go another way' $P \
  'condition = "other_way > 0" # a refund the other way' \
  'condition = "other_way > 1000" # a refund the other way'
breaks 'an exchange may go another way' $P \
  'condition = "other_way > 0" # an exchange the other way' \
  'condition = "other_way > 1000" # an exchange the other way'
breaks 'a sale under cost passes' $P \
  'condition = "under_cost > 0" # a sale under cost' \
  'condition = "under_cost > 1000" # a sale under cost'
breaks 'an invoice under cost passes' $P \
  'condition = "under_cost > 0" # an invoice under cost' \
  'condition = "under_cost > 1000" # an invoice under cost'
breaks 'a quote under cost passes' $P \
  'condition = "under_cost > 0" # a quote under cost' \
  'condition = "under_cost > 1000" # a quote under cost'
breaks 'an exchange under cost passes' $P \
  'condition = "under_cost > 0" # an exchange under cost' \
  'condition = "under_cost > 1000" # an exchange under cost'
breaks 'an agent undoes trade alone' $P \
  'undoes_trade > 0" # an agent'\''s undoing' \
  'undoes_trade > 1" # an agent'\''s undoing'
breaks 'a person is stopped like an agent' $P \
  'condition = "actor.kind == \"agent\" && undoes_trade > 0" # an agent'\''s undoing' \
  'condition = "undoes_trade > 0" # an agent'\''s undoing'
breaks 'the discount of an exchange is not judged' $P \
  'condition = "lines.any(l, l.discount * 100 > l.quantity * l.unit_price * 20)" # an exchange'\''s discount' \
  'condition = "lines.any(l, l.discount * 100 > l.quantity * l.unit_price * 2000)" # an exchange'\''s discount'
breaks 'staff may do payment.reverse all day' $P \
  'limits = { per_day = "20" } # payment.reverse:' \
  'limits = { per_day = "200" } # payment.reverse:'
breaks 'staff may do invoice.void all day' $P \
  'limits = { per_day = "20" } # invoice.void:' \
  'limits = { per_day = "200" } # invoice.void:'
breaks 'staff may do refund.reverse all day' $P \
  'limits = { per_day = "20" } # refund.reverse:' \
  'limits = { per_day = "200" } # refund.reverse:'
breaks 'staff may give back all day' $P \
  'limits = { per_day = "20" } # refund.record:' \
  'limits = { per_day = "200" } # refund.record:'
breaks 'the share of the discount on the whole is not counted, a sale' $P \
  '20 || (l.discount * lines.sum(k, k.quantity * k.unit_price - k.discount) + order_discount * (l.quantity * l.unit_price - l.discount)) * 100 > l.quantity * l.unit_price * lines.sum(k, k.quantity * k.unit_price - k.discount) * 20)" # a sale' \
  '20 || false && (l.discount * lines.sum(k, k.quantity * k.unit_price - k.discount) + order_discount * (l.quantity * l.unit_price - l.discount)) * 100 > l.quantity * l.unit_price * lines.sum(k, k.quantity * k.unit_price - k.discount) * 20)" # a sale'
breaks 'the number on the paper is not looked for' $J \
  'd.number = upper(btrim($2))' \
  'd.number = null'
breaks 'the number is taken as typed' $J \
  'upper(btrim($2))' \
  '$2'
breaks 'a clerk is told the loss in a hold' $C \
  '        say_known(error, classes);' \
  '        say_known(error, &BTreeSet::from([COST.to_string()]));'
breaks 'the loss stays among the facts of the rules' $C \
  'leave_out(rules, &format!("facts.{name}"));' \
  'let _ = (rules, name);'
breaks 'the event of a request tells the loss' $C \
  'known.retain(|fact| may_read(fact, classes));' \
  'known.retain(|_| true);'
breaks 'who decides is told the loss, whoever they are' $S \
  'classed::known_to(&known, &self.classes_of(principal).await)' \
  'classed::known_to(&known, &std::collections::BTreeSet::from([classed::COST.to_string()]))'
breaks 'who decides is not told what it gives away' $S \
  'request[classed::KNOWN] = json!(words);' \
  'let _ = &words;'
breaks 'a warning says the loss to a clerk' $L \
  'json!({"class": class, "message": without, "fields": [fact.name]})' \
  'json!({"class": class, "message": with.replace("{}", value), "fields": [fact.name]})'
breaks 'nobody is warned' $L \
  'warnings.extend(told_of);' \
  'drop(told_of);'
breaks 'the rules are not given what the command knew' $L \
  'judged_inputs[fact.name] = json!(value);' \
  'judged_inputs[fact.name] = json!("0");'
breaks 'describe says nothing of the facts' $L \
  'described["facts"] = json!(facts);' \
  'let _ = &facts;'
breaks 'a fact may have the name of an input' $M \
  'if taken.contains(&fact.name) {' \
  'if false && taken.contains(&fact.name) {'
breaks 'the limit does not say who can go on' $N \
  'A manager, or another whose' \
  'Nobody, nor another whose'
breaks 'a sale tells no fact' $A \
  '"sale.record" | "invoice.issue" | "quote.accept" => vec![UNDER_COST]' \
  '"invoice.issue" | "quote.accept" => vec![UNDER_COST]'
breaks 'the loss is of no class' $A \
  'class: Some(COST),' \
  'class: None,'
breaks 'staff may exchange all day' $P \
  'limits = { per_day = "20" } # exchange.record:' \
  'limits = { per_day = "200" } # exchange.record:'

if run_tests | grep -qE '^(FAIL |NOBUILD|error: could not compile)'; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks: $caught caught, $missed missed or not run"
[ "$missed" -eq 0 ] && exit 1 || exit 2
