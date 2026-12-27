#!/usr/bin/env bash
# Purchase history (milestone M8, task 6b; design m8-shop-track.md, section 19.2.6), tested: each line below breaks, on
# purpose, a promise of the customers module's purchase history. The view reporting.purchase has one row per line of a
# posted sale, an invoice not voided, a posted refund and an exchange's sale (called exchange), a refund's signed below
# zero; a reversed document is left out; the party is the survivor of the document's; a visit is one sale or invoice,
# not an exchange; bought_net is net of returns and before tax; the day is the business's; a caller sees only the
# units it may. The subject is a pack object: installed by the installer alone, its measures after it, set anew by an
# upgrade, taken away with its pack unless a saved report of the business's own reads it. customer.get gives the
# survivor's last 20 documents, newest first, and the totals. The shop world names customers and merges a duplicate,
# and its key counts each customer under the survivor, a refund taken away and an exchange no visit. Every break must
# make at least one of the tests named in run_tests fail. The files are restored after each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the files it changes:
#   verification/M8/T6b-purchases-mutations.sh
# or only the breaks whose description holds some words: ONLY="visit" verification/M8/T6b-purchases-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
[ -f "$root/.dev/local.env" ] && . "$root/.dev/local.env"
V=crates/ledger-mod-customers/migrations/0003_purchases.sql
K=migrations/0068_subjects.sql
# control.install_subject and control.pack_object_use, as task 8b-3 (0069) replaces 0068's
K69=migrations/0069_variant_groupings.sql
# control.pack_object_use is replaced in 0077 (M8, what a removed pack leaves behind)
L0077=migrations/0077_settings_in_profile.sql
G=crates/ledger-gate/src/packs.rs
P=crates/ledger-services/src/packs/plan.rs
R=crates/ledger-mod-customers/src/reads.rs
PACK=packs/domain/customers-1.1.toml
W=crates/ledger-sim/src/world/shop_small.rs
# these functions are replaced in 0079 (M8, the value of a setting taken back)
L0079=migrations/0079_setting_unset.sql
PURCHASES=crates/ledger-mod-customers/migrations/0005_purchases_by_day.sql
files="$V $K $K69 $G $P $R $PACK $W $L0077 $L0079 $PURCHASES"
for f in $files; do
  if ! git ls-files --error-unmatch -- "$f" >/dev/null 2>&1; then echo "$f is not known to git: stage it first" >&2; exit 64; fi
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
# a break that does not build proves nothing: it is counted as missed
# not `cargo test -q`: it prints no "test <name> ... FAILED" line (found in M5, task 1)
# the service's tests run the built tql and ledger-sim: they are built first
run_tests() {
  if ! scripts/capped cargo build -q -p tql -p ledgerd -p ledger-sim >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p ledgerd --test purchases --test sales_service --no-run >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p ledger-sim --test shop_small --no-run >/dev/null 2>&1; then
    echo "NOBUILD"; return
  fi
  scripts/capped cargo test -p ledgerd --test purchases --no-fail-fast 2>&1 \
    | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
  scripts/capped cargo test -p ledger-sim --test shop_small --no-fail-fast 2>&1 \
    | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
  scripts/capped cargo test -p ledgerd --test sales_service --no-fail-fast 2>&1 \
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

breaks 'a refund'\''s row not signed below zero' $PURCHASES \
  'case when d.doc_type = '\''refund'\'' then -1 else 1 end as sign' \
  '1 as sign'
breaks 'an exchange'\''s sale not called exchange' $PURCHASES \
  'then '\''exchange'\'' else d.doc_type end as kind' \
  'then d.doc_type else d.doc_type end as kind'
breaks 'a voided invoice counted' $PURCHASES \
  '(d.doc_type = '\''invoice'\'' and d.status in ('\''issued'\'', '\''part_paid'\'', '\''paid'\'', '\''credited'\''))' \
  '(d.doc_type = '\''invoice'\'' and d.status in ('\''issued'\'', '\''part_paid'\'', '\''paid'\'', '\''credited'\'', '\''voided'\''))'
breaks 'a reversed sale or refund counted' $PURCHASES \
  '(d.doc_type in ('\''sale'\'', '\''refund'\'') and d.status = '\''posted'\'')' \
  '(d.doc_type in ('\''sale'\'', '\''refund'\'') and d.status in ('\''posted'\'', '\''reversed'\''))'
breaks 'invoices left out' $PURCHASES \
  'or (d.doc_type = '\''invoice'\'' and d.status in' \
  'or (false and d.status in'
breaks 'the party as written, not its survivor' $PURCHASES \
  's.id = coalesce(p.merged_into_id, p.id)' \
  's.id = p.id'
breaks 'a visit on every line' $PURCHASES \
  'and l.line_no = (select pg_catalog.min(x.line_no) from kernel.document_line x' \
  'and l.line_no >= (select pg_catalog.min(x.line_no) from kernel.document_line x'
breaks 'an exchange counted as a visit' $PURCHASES \
  'case when d.kind in ('\''sale'\'', '\''invoice'\'')' \
  'case when d.kind in ('\''sale'\'', '\''invoice'\'', '\''exchange'\'')'
breaks 'net with its tax' $PURCHASES \
  'd.sign * (l.total_minor - coalesce(l.tax_minor, 0)) as net_minor' \
  'd.sign * l.total_minor as net_minor'
breaks 'a refund'\''s units counted as bought' $PURCHASES \
  'case when d.sign > 0 then l.quantity else 0 end::numeric(28, 4) as bought_qty' \
  'l.quantity::numeric(28, 4) as bought_qty'
breaks 'a refund'\''s units not counted as returned' $PURCHASES \
  'case when d.sign < 0 then l.quantity else 0 end::numeric(28, 4) as returned_qty' \
  '0::numeric(28, 4) as returned_qty'
breaks 'every unit seen, whatever the caller'\''s scope' $PURCHASES \
  'or d.org_unit_id::text = any ((select pg_catalog.string_to_array(' \
  'or true or d.org_unit_id::text = any ((select pg_catalog.string_to_array('
breaks 'the day in UTC, not the business'\''s zone' $PURCHASES \
  '(d.effective_at at time zone b.time_zone)::date as day' \
  '(d.effective_at at time zone '\''UTC'\'')::date as day'
breaks 'an upgrade adds to the groupings it had (not set anew)' $K69 \
  '  delete from control.report_grouping x where x.business_id = b and x.subject_code = code;' \
  '  perform 1;'
breaks 'the subject kept when retired' $K \
  '  delete from control.report_subject x where x.business_id = b and x.code = code;' \
  '  perform 1;'
breaks 'retired though a saved report reads it' $L0079 \
  '                     where p.subject_code = code)) x;' \
  '                     where false)) x;'
breaks 'subject.install not the installer'\''s alone' $G \
  '    "subject.install",' \
  '    "subject.instal1",'
breaks 'a measure does not wait for its pack'\''s subject' $G \
  '                kind: "subject",' \
  '                kind: "subjects",'
breaks 'a pack'\''s removal releases its subject (not retired)' $P \
  '        "subject" => ("subject.retire", serde_json::json!({"code": code})),' \
  ''
breaks 'an upgrade refuses to change a subject' $P \
  '"rule" | "calculation" | "permission" | "measure" | "report" | "subject"' \
  '"rule" | "calculation" | "permission" | "measure" | "report"'
breaks 'the history past 20 documents' $R \
  'order by r.day desc, r.document desc limit 20' \
  'order by r.day desc, r.document desc limit 21'
breaks 'the history oldest first' $R \
  'order by d.day desc, d.document desc) from documents d), '\''[]'\''::jsonb),' \
  'order by d.day, d.document) from documents d), '\''[]'\''::jsonb),'
breaks 'the history of the party named, not of its survivor' $R \
  'select mod_customers.survivor(p.id) as id from kernel.party p' \
  'select p.id as id from kernel.party p'
breaks 'no totals' $R \
  'customer["totals"] = totals;' \
  'let _ = totals;'
breaks 'bought_net reads the gross' $PACK \
  'column = "net_minor"' \
  'column = "bought_gross"'
breaks 'no grouping by party' $PACK \
  '  { code = "party", kind = "column", column = "party" },' \
  ''
breaks 'the world never merges its duplicate' $W \
  'if self.merged || !self.duplicate_bought || day < MERGE_DAY {' \
  'if true {'
breaks 'the world names no customer' $W \
  'if below(&mut self.customers, 4) != 0 {' \
  'if true {'
breaks 'the key counts a duplicate apart from its survivor' $W \
  '.entry(survivor.get(&party).cloned().unwrap_or(party))' \
  '.entry(party)'
breaks 'the key adds a refund instead of taking it away' $W \
  'entry.net -= net_of(pairs, price, percent(sale));' \
  'entry.net += net_of(pairs, price, percent(sale));'
breaks 'the key counts an exchange as a visit' $W \
  '                    entry.returned += returned;' \
  '                    entry.returned += returned; entry.visits += 1;'

# Not here: a subject over a view that is not there, or a column the view lacks, refused by subject.install; a code
# the core holds refused to a pack: no pack in the repository tries either, and the gate's own checks of a manifest
# come first. The read group: stored, not enforced (the view scopes the rows, as the journal's does).

if run_tests | grep -qE '^(FAIL |NOBUILD|error: could not compile)'; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks: $caught caught, $missed missed or not run"
[ "$missed" -eq 0 ] && exit 1 || exit 2
