#!/usr/bin/env bash
# What a paper still needs, said by the answer that books it (milestone M8), tested: each line below breaks, on purpose, a promise of it. Every break must make at least one of the tests named in run_tests fail. The files are restored after each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the files it changes:
#   verification/M8/papers-that-wait-mutations.sh
# or only the breaks whose description matches a pattern:
#   ONLY="days" verification/M8/papers-that-wait-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
[ -f "$root/.dev/local.env" ] && . "$root/.dev/local.env"
G=crates/ledger-gate/src/lib.rs
L=crates/ledger-mod-sales/src/lib.rs
P=packs/country/sg-papers-1.1.toml
T=crates/tql/src/main.rs
C=crates/ledger-control/src/templates.rs
Q=migrations/0110_papers_that_wait.sql
files="$G $L $P $Q $T $C"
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
     || ! scripts/capped cargo test -q -p ledgerd --test papers --no-run >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p tql --test tql --no-run >/dev/null 2>&1; then echo "NOBUILD"; return; fi
  { scripts/capped cargo test -p ledgerd --test papers --no-fail-fast
    scripts/capped cargo test -p tql --test tql --no-fail-fast -- the_report_as_a_table; } 2>&1 | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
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

breaks 'nobody says that a paper waits' $G \
  'self.with_its_papers(principal, command, told).await' \
  'told'
breaks 'who says yes to it is not told' $G \
  'every.flat_map(|held| held.papers()).copied().collect()' \
  'every.take(0).flat_map(|held| held.papers()).copied().collect()'
breaks 'who may only book it hears nothing' $G \
  '"select set_config('\''ledger.scope'\'', '\''all'\'', true)")' \
  '"select 1")'
breaks 'a voided paper waits still' $G \
  'and d.number = $2 and d.status not in ('\''reversed'\'', '\''voided'\'')' \
  'and d.number = $2'
breaks 'nobody asks what a refund corrects' $G \
  'trade["corrects_type"] = json!(doc_type);' \
  'let _ = doc_type;'
breaks 'the sale is silent' $L \
  '        &["document"]' \
  '        &[]'
breaks 'a full tax invoice has no days' $P \
  'issue_within = 30 # from the day of the supply' \
  ''
breaks 'the last day is not told' $G \
  'warning["issue_by"] = by.clone();' \
  'let _ = by;'
breaks 'the last day is one too late' $G \
  '::date + t.issue_within, ' \
  '::date + t.issue_within + 1, '
breaks 'the days are left out of the words' $G \
  'format!(". It has to be issued by {by}, within {days} days")' \
  '{ let _ = (by, days); String::new() }'
breaks 'the invoice is silent' $L \
  '"invoice.issue" | "quote.accept" | "refund.record" => &["document"],' \
  '"quote.accept" | "refund.record" => &["document"],'
breaks 'the refund is silent' $L \
  '"invoice.issue" | "quote.accept" | "refund.record" => &["document"],' \
  '"invoice.issue" | "quote.accept" => &["document"],'
breaks 'an exchange speaks of what came back alone' $L \
  '"exchange.record" => &["refund", "sale"],' \
  '"exchange.record" => &["refund"],'
breaks "a line does not say that its total holds the GST" $C \
  '("line_total", Some(tax)) if says_tax =>' \
  '("line_total", Some(tax)) if says_tax && tax.is_empty() =>'
breaks "a line whose price is before GST says that it holds it" $C \
  'let in_line = if adding.tax_below { "excl." } else { "incl." };' \
  'let in_line = "incl.";'
breaks 'the database forgets the days' $Q \
  '(d ->> '\''issue_within'\'')::integer)' \
  'null)'
breaks 'an upgrade leaves the days as they were' $Q \
  ', issue_within = excluded.issue_within;' \
  ';'
breaks 'a file of commands is silent about its warnings' $T \
  'under.push(warnings_under(&line["reply"]));' \
  'under.push(String::new());'
breaks 'what to run instead is left out under a line' $T \
  'said.extend(all(&reply["warnings"]).iter().map(warned));' \
  'said.extend(all(&reply["warnings"]).iter().map(|one| warned(&one["message"])));'

if run_tests | grep -qE '^(FAIL |NOBUILD|error: could not compile)'; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks: $caught caught, $missed missed or not run"
[ $((caught+missed)) -gt 0 ] || { echo "no break matches: nothing is proved"; exit 2; }
[ "$missed" -eq 0 ] && exit 1 || exit 2
