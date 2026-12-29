#!/usr/bin/env bash
# The tax return (milestone M8, task 7a, change 4), tested: each line below breaks a promise of the return on purpose: of what the pack
# says, of how the papers are put into boxes, of the sums, or of the words beside them. Every break must make at least one of the tests
# named in run_tests fail. The files are restored after each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the files it changes:
#   verification/M8/T7a4-gst-return-mutations.sh
# or only the breaks whose description holds some words:
#   ONLY="box 13" verification/M8/T7a4-gst-return-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
[ -f "$root/.dev/local.env" ] && . "$root/.dev/local.env"
V=migrations/0108_tax_returns.sql
W=migrations/0111_tax_invoice_of_a_receipt.sql
G=crates/ledger-gate/src/tax_returns.rs
C=crates/ledger-control/src/tax_returns.rs
P=packs/country/sg-1.2.toml
L=crates/ledger-services/src/packs/plan.rs
H=crates/ledger-gate/src/handlers/sections.rs
files="$V $W $G $C $P $L $H"
for f in $files; do
  if ! git ls-files --error-unmatch -- "$f" >/dev/null 2>&1; then echo "$f is not known to git: stage it first" >&2; exit 64; fi
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
# a break that does not build proves nothing: it is counted as missed
# not `cargo test -q`: it prints no "test <name> ... FAILED" line (found in M5, task 1)
run_tests() {
  if ! scripts/capped cargo build -q -p ledgerd >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p ledgerd --test gst_return --no-run >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p ledger-control --lib --no-run >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p ledger-gate --test pack_sections --no-run >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p ledger-services --test pack_plan_sections --no-run >/dev/null 2>&1; then
    echo "NOBUILD"; return
  fi
  { scripts/capped cargo test -p ledger-control --lib tax_returns --no-fail-fast 2>&1
    scripts/capped cargo test -p ledger-services --test pack_plan_sections --no-fail-fast 2>&1
    scripts/capped cargo test -p ledger-gate --test pack_sections a_tax_return --no-fail-fast 2>&1
    scripts/capped cargo test -p ledgerd --test gst_return --no-fail-fast 2>&1; } \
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

breaks 'dollars are rounded, not cut' $C \
  'minor / unit * unit' \
  '(minor + unit / 2) / unit * unit'
breaks 'box 4 adds the exact sums' $C \
  'cut(more.1 - less.1)' \
  'cut(more.0 - less.0)'
breaks 'what is taken away is added' $C \
  '(more.0 - less.0, cut(' \
  '(more.0 + less.0, cut('
breaks 'the small sum holds on one side of nought only' $C \
  '&& entered.abs() < small' \
  '&& (0..small).contains(&entered)'
breaks 'five dollars are a small sum' $C \
  '&& entered.abs() < small' \
  '&& entered.abs() <= small'
breaks 'nothing at all is a small sum' $C \
  '&& entered != 0' \
  '&& entered != 1'
breaks 'a negative box 13 is offered to enter' $C \
  'entered < 0 && line["negative"] == false' \
  'entered < 0 && line["negative"] == true'
breaks 'what is not covered is a figure' $C \
  'said["not_covered"] = json!(why);' \
  'said["not_covered"] = json!(why); said["exact_minor"] = json!(0);'
breaks 'filed by the end of the same month' $C \
  'i64::from(month) - 1 + months;' \
  'i64::from(month) - 1 + months * 0;'
breaks 'a return of any days' $C \
  '(part.trim().len() == 7)' \
  '(part.trim().len() >= 7)'
breaks 'a return of two years' $C \
  'const MOST_MONTHS: i64 = 12;' \
  'const MOST_MONTHS: i64 = 24;'
breaks 'nobody is told to keep a copy' $C \
  'Keep a copy of what you filed.".into()' \
  '".into()'
breaks 'nobody is told that it wasn'\''t reviewed' $C \
  'said.push(review.to_string());' \
  'let _ = review;'
breaks 'what to look at stands under what was left out on purpose' $C \
  '.partition(|one| one["what"] == "left-out")' \
  '.partition(|one| one["what"] != "left-out")'
breaks 'a code in two boxes' $C \
  'if let Some((_, other)) = before.iter().find(|(taken, _)| *taken == code) {' \
  'if let Some((_, other)) = before.iter().find(|(taken, _)| *taken == "none") {'
breaks 'a sum of a box that isn'\''t there' $C \
  'if !figures.contains(other) {' \
  'if other.is_empty() {'
breaks 'the plan takes any return' $L \
  'for wrong in ledger_control::tax_returns::faults(&given) {' \
  'for wrong in ledger_control::tax_returns::faults(&given).into_iter().skip(9) {'
breaks 'a line'\''s codes are nobody'\''s to check' $L \
  'if let Some((list, inner)) = input.split_once('\''.'\'') {' \
  'if let Some((list, inner)) = input.split_once('\''!'\'') {'
breaks 'purchases at 0% stand in no box' $P \
  'codes = ["TX", "ZP"]' \
  'codes = ["TX"]'
breaks 'goods received are not named' $P \
  'without_lines = true' \
  'without_lines = false'
breaks 'the pack changes another thing' $P \
  'default = "PAYNOW-CLEARING"' \
  'default = "CARD-CLEARING"'
breaks 'a sale of before the registration, undone after it, is named apart from it' $G \
  'when r.tax_minor <> 0 and (not r.inside or r.registered <> '\''yes'\'') then' \
  'when r.tax_minor <> 0 and not r.inside then'
breaks 'GST paid before the registration is set off against what was charged' $G \
  "case when r.tax_side = 'purchase' then 'bought-' else '' end" \
  "case when r.tax_side = 'purchase' then '' else '' end"
breaks 'after the registration is before it' $G \
  'when least(r.day, r.document_day) < $4::date' \
  'when least(r.day, r.document_day) < $5::date + 9'
breaks 'a code no box knows is dropped' $G \
  'else '\''in-no-box'\'' end as what' \
  'else null end as what'
breaks 'the return is of all the months asked' $G \
  '"select min(d.day) filter (where d.reg)::text' \
  '"select min(d.day)::text'
breaks 'a registration with a gap is one return' $G \
  '"select $2::date - $1::date + 1 = $3"' \
  '"select $2::date - $1::date + 1 >= $3"'
breaks 'nobody is told when the registration begins' $G \
  'format!(" (it is from {day})")' \
  '{ let _ = day; String::new() }'
breaks 'revenue counts what isn'\''t in the days' $G \
  'e.effective_at < ($5::date + 1)::timestamp at time zone z.tz' \
  'e.effective_at < ($3::date + 90)::timestamp at time zone z.tz'
breaks 'revenue has its books'\'' sign' $G \
  'coalesce(-sum(mv.minor), 0)::bigint, null' \
  'coalesce(sum(mv.minor), 0)::bigint, null'
breaks 'a tax account moved by hand is not told' $G \
  'and l.document_id = mv.document_id and l.tax_code is not null)), ' \
  'and l.tax_code is not null)), '
breaks 'takings by hand are in box 13 and nobody says so' $G \
  'from untaxed u group by u.box having sum(u.minor) <> 0' \
  'from untaxed u where false group by u.box'
breaks 'every sale is named as takings by hand' $G \
  'and c.document_id = mv.document_id and c.tax_code is not null)' \
  'and c.document_id = mv.document_id and c.tax_code is null)'
breaks 'a hand entry on the input account is output tax' $G \
  '('\''tax.input_account'\'', '\''input'\'')' \
  '('\''tax.input_account'\'', '\''output'\'')'
breaks 'the papers behind a box are of every box' $G \
  'ln.box = $7 and ln.side = w.tax_side' \
  'ln.side = w.tax_side'
breaks 'there are more papers and nobody says so' $G \
  'if count > limit {' \
  'if count < limit {'
breaks 'what is undone stands in the box of its paper only once' $G \
  'group by w.day, w.document, w.undone, w.invoice, w.invoiced_on), \' \
  'group by w.day, w.document, w.undone, w.invoice, w.invoiced_on having min(w.undone) = '\''no'\''), \'
breaks 'a return names a code nobody has' $V \
  'if missing is not null then' \
  'if missing is null and code is null then'
breaks 'nobody is told how many more papers there are' $C \
  'let more = count - numbers.len() as i64;' \
  'let more = 0 * count;'
breaks 'zero-rated sales stand in no box' $P \
  'codes = ["ZR"]' \
  'codes = []'
breaks 'blocked purchases are not said to be left out' $P \
  'left_out = ["OS", "NR", "BL"]' \
  'left_out = ["OS", "NR"]'
breaks 'a part is shown as the whole' $G \
  'and not foundation.sees_unit(u.id))"' \
  'and foundation.sees_unit(u.id) is null)"'
breaks 'a minus is lost' $C \
  'format!("{sign}{plain}")' \
  '{ let _ = sign; plain.to_string() }'
breaks 'revenue counts what was sold before the registration' $G \
  'e.effective_at >= ($4::date)::timestamp at time zone z.tz' \
  'e.effective_at >= ($2::date)::timestamp at time zone z.tz'
breaks 'a row has no place among the events' $W \
  'ev.seq as event_seq' \
  'null::bigint as event_seq'
breaks 'the gate takes any return' $H \
  'match ledger_control::tax_returns::faults(&inputs).first() {' \
  'match ledger_control::tax_returns::faults(&inputs).get(9) {'

if run_tests | grep -qE '^(FAIL |NOBUILD|error: could not compile)'; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks: $caught caught, $missed missed or not run"
[ "$missed" -eq 0 ] && exit 1 || exit 2
