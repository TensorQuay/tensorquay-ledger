#!/usr/bin/env bash
# The papers of a shop registered for GST in Singapore (milestone M8, task 7b, second part), tested: each line below breaks, on purpose, a
# promise of theirs. Every break must make at least one of the tests named in run_tests fail. The files are restored after each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the files it changes:
#   verification/M8/T7b2-papers-sg-mutations.sh
# or only the breaks whose description matches a pattern:
#   ONLY="address" verification/M8/T7b2-papers-sg-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
[ -f "$root/.dev/local.env" ] && . "$root/.dev/local.env"
T=crates/ledger-control/src/templates.rs
G=crates/ledger-gate/src/lib.rs
P=packs/country/sg-papers-1.0.toml
Q=migrations/0106_papers_with_no_gap.sql
V=crates/ledger-services/src/exports/mod.rs
M=crates/tql/src/main.rs
S=crates/ledger-control/src/setup.rs
U=crates/ledger-gate/src/setup.rs
K=crates/ledger-services/src/packs/plan.rs
R=crates/ledger-services/src/exports/printed.rs
files="$T $G $P $Q $V $M $S $U $K $R"
for f in $files; do
  if ! git ls-files --error-unmatch -- "$f" >/dev/null 2>&1; then echo "$f is not known to git: stage it first" >&2; exit 64; fi
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
# a break that does not build proves nothing: it is counted as missed (the packs and the module's migrations are built in)
# not `cargo test -q`: it prints no "test <name> ... FAILED" line (found in M5, task 1)
run_tests() {
  if ! scripts/capped cargo build -q -p ledgerd -p tql >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p ledger-control --lib --no-run >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p ledgerd --test papers --test registered --no-run >/dev/null 2>&1; then
    echo "NOBUILD"; return
  fi
  { scripts/capped cargo test -p ledger-control --lib templates --no-fail-fast 2>&1
    scripts/capped cargo test -p ledgerd --test papers --no-fail-fast 2>&1
    scripts/capped cargo test -p ledgerd --test registered the_set_up --no-fail-fast 2>&1; } \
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

breaks 'a thousand itself needs a full invoice' $P \
  'total_with_tax <= 1000.00' \
  'total_with_tax < 1000.00'
breaks 'the bound is looked at before GST' $P \
  'total_with_tax > 1000.00' \
  'before_tax > 1000.00'
breaks 'a sale over a thousand to somebody named is a receipt' $P \
  'doc_types = ["invoice", "sale"]' \
  'doc_types = ["invoice"]'
breaks 'a sale to a name alone waits for the address' $P \
  '(doc_type == "invoice" || customer_known)' \
  '(doc_type == "invoice" || has_customer)'
breaks 'a sale to nobody named is a tax invoice' $P \
  '(doc_type == "invoice" || customer_known)' \
  '(doc_type == "invoice" || !has_customer || customer_known)'
breaks 'the full invoice needs no address of the customer' $P \
  'requires = ["business_name", "business_address", "business_gst_no", "customer", "customer_address"]' \
  'requires = ["business_name", "business_address", "business_gst_no", "customer"]'
breaks 'the credit note can'\''t name its invoice' $G \
  'trade["credit_of"] = json!(said);' \
  'let _ = said;'
breaks 'what is required is not looked at' $G \
  '        without_a_gap(chosen, &trade, number)?;' \
  '        let _ = without_a_gap(chosen, &trade, number);'
breaks 'a hidden field is told as a missing one' $T \
  'let hidden = name.starts_with("customer") && document["customer_hidden"] == true;' \
  'let hidden = false;'
breaks 'the customer'\''s fields are asked for of nobody' $T \
  '|| document["has_customer"] == true)' \
  '|| !name.is_empty())'
breaks 'the way isn'\''t valid on the paper'\''s day' $T \
  '--value <{what}> --valid-from {day}"' \
  '--value <{what}>, {day}"'
breaks 'registered today counts for every day' $G \
  ''\''registered'\'', coalesce(control.setting_on('\''tax.registered'\'', \' \
  ''\''registered'\'', coalesce(control.setting_on('\''tax.registered'\'', current_date) ->> '\''value'\'' = '\''true'\'', false), '\''unused'\'', coalesce(control.setting_on('\''tax.registered'\'', \'
breaks 'today'\''s address of the shop on an old paper' $G \
  ''\''business_address'\'', control.setting_on('\''tax.business_address'\'', \' \
  ''\''business_address'\'', control.setting_on('\''tax.business_address'\'', current_date) ->> '\''value'\'', '\''unused'\'', control.setting_on('\''tax.business_address'\'', \'
breaks 'a day without an address stays without' $G \
  '(v.version = pv.version or v.valid_from > d.effective_at)' \
  '(v.version = pv.version and v.valid_from <= d.effective_at)'
breaks 'the last address in place of the first after that day' $G \
  'order by (v.valid_from <= d.effective_at) desc, v.valid_from, v.version desc limit 1) end, \' \
  'order by v.version desc limit 1) end, \'
breaks 'other supplies are left out' $T \
  'lines.filter(|line| line["tax_rate"].is_null())' \
  'lines.filter(|line| line["tax_rate"].is_boolean())'
breaks 'the tax goes by no name' $T \
  '("total", Some(tax)) => format!("Total including {tax}"),' \
  '("total", Some(_)) => "Total".to_string(),'
breaks 'what explains the total stands above it' $T \
  '    if !adding.tax_under {' \
  '    if !names.is_empty() {'
breaks 'the tax is added a second time' $T \
  'if adding.tax_below && !named("tax_by_rate") {' \
  'if adding.tax_below {'
breaks 'the database forgets what is required' $Q \
  'coalesce(d -> '\''requires'\'', '\''[]'\''), d ->> '\''tax_name'\'')' \
  ''\''[]'\'', d ->> '\''tax_name'\'')'
breaks 'a receipt waits for the address' $P \
  'requires = ["business_name", "business_gst_no"]' \
  'requires = ["business_name", "business_address", "business_gst_no"]'
breaks 'what comes back of a receipt waits for the shop'\''s address' $P \
  'requires = ["business_name", "business_gst_no", "credit_of", "customer"]' \
  'requires = ["business_name", "business_address", "business_gst_no", "credit_of", "customer"]'
breaks 'a paper without the number says nothing' $T \
  'if document["registered"] == true && taxed && !shown("business_gst_no") {' \
  'if document["registered"] == false && taxed && !shown("business_gst_no") {'
breaks 'told where there is no tax on the paper' $T \
  '&& taxed && !shown(' \
  '&& !shown('
breaks 'told to who isn'\''t registered' $T \
  'if document["registered"] == true && taxed' \
  'if taxed'
breaks 'a page keeps its warnings to itself' $V \
  'if answer["warnings"].is_array() {' \
  'if answer["warnings"].is_string() {'
breaks 'a terminal shows the warnings in place of the paper' $M \
  '.filter(|(field, _)| *field != "warnings")' \
  '.filter(|(field, _)| !field.is_empty())'
breaks 'the set-up names no pack of papers' $S \
  'if let Some(file) = found.papers {' \
  'if let Some(file) = found.papers.filter(|file| file.is_empty()) {'
breaks 'the set-up names it to who isn'\''t registered' $U \
  '!not_registered && has(country)' \
  'has(country)'
breaks 'the set-up names it once it is there' $U \
  '&& !has(papers))' \
  '&& !papers.is_empty())'
breaks 'an erased customer'\''s papers can'\''t be printed' $G \
  'case when cp.redacted_at is not null and foundation' \
  'case when cp.redacted_at is null and cp.redacted_at is not null and foundation'
breaks 'a line without a rate says nothing' $T \
  '            None => text("tax_code_name"),' \
  '            None => String::new(),'
breaks 'a line doesn'\''t say its rate' $T \
  'Some(rate) => format!("{}%", quantity(&json!(rate))),' \
  'Some(_) => String::new(),'
breaks 'who may not see the address learns that there is none' $T \
  'document["customer_hidden"] == true || given("customer_address")' \
  'given("customer_address")'
breaks 'a UEN alone makes nobody known' $T \
  '|| given("customer_uen");' \
  '|| given("customer_none");'
breaks 'the refusal'\''s command holds from today' $T \
  'format!(" --effective-at {at}")' \
  '{ let _ = at; String::new() }'
breaks 'the refusal'\''s command is refused for a paper older than its customer' $G \
  'greatest(d.effective_at, min(v.valid_from))' \
  'least(d.effective_at, min(v.valid_from))'
breaks 'a field of the business'\''s own stops the pack' $K \
  '"field" => laid != Laid::Profile' \
  '"field" => false'
breaks 'a public field of its own is taken for the personal one' $G \
  ''\''field_class'\'', f.field_class, '\''scale'\'', f.scale' \
  ''\''field_class'\'', '\''personal'\'', '\''scale'\'', f.scale'
breaks 'a long address ends in three points' $R \
  '"business_name" | "business_address" | "customer" | "customer_address" => {' \
  '"business_name" => {'
breaks 'a small credit note waits for the address' $P \
  'corrects_total > 1000.00 && (' \
  'corrects_total > 0.00 && ('
breaks 'the refund'\''s own size decides, not its invoice'\''s' $T \
  'let corrected = document["corrects_total_minor"].as_i64()' \
  'let corrected = document["total_minor"].as_i64()'
breaks 'a credit note doesn'\''t know what it corrects' $G \
  'trade["corrects_type"] = json!(doc_type);' \
  'let _ = doc_type;'

if run_tests | grep -qE '^(FAIL |NOBUILD|error: could not compile)'; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks: $caught caught, $missed missed or not run"
[ $((caught+missed)) -gt 0 ] || { echo "no break matches: nothing is proved"; exit 2; }
[ "$missed" -eq 0 ] && exit 1 || exit 2
