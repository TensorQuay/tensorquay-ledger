#!/usr/bin/env bash
# A report is a page for a person (milestone M8), tested: each line below breaks, on purpose, a promise of it. A period in
# words is worked out when it is asked; a line stands there when something in the period belongs to it; every column has a head
# a person reads; places and things have their names, a customer never; a share is true on the page and exact in the file. Every
# break must make at least one of the tests named in run_tests fail. The files are restored after each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the files it changes:
#   verification/M8/readable-reports-mutations.sh
# or only the breaks whose description holds some words:
#   ONLY="the file" verification/M8/readable-reports-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
[ -f "$root/.dev/local.env" ] && . "$root/.dev/local.env"
R=crates/ledger-control/src/reports.rs
G=crates/ledger-gate/src/reports.rs
H=crates/ledger-gate/src/handlers/reports.rs
D=crates/ledger-services/src/exports/said.rs
P=crates/ledger-services/src/exports/page.rs
X=crates/ledger-services/src/exports/mod.rs
M=migrations/0094_report_words.sql
S=packs/domain/stock-1.5.toml
F=packs/trade/fashion-retail-1.1.toml
L=crates/ledger-services/src/packs/plan.rs
files="$R $G $H $D $P $X $M $S $F $L"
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
     || ! scripts/capped cargo test -q -p ledger-control --test measure_windows --no-run >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p ledger-services --lib --no-run >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p ledgerd --test stock --test fashion --no-run >/dev/null 2>&1; then
    echo "NOBUILD"; return
  fi
  { scripts/capped cargo test -p ledger-control --test measure_windows --no-fail-fast
    scripts/capped cargo test -p ledger-services --lib --no-fail-fast exports::
    scripts/capped cargo test -p ledgerd --test stock --no-fail-fast -- a_sold_out_size stock_on_hand_names
    scripts/capped cargo test -p ledgerd --test fashion --no-fail-fast; } 2>&1 \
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

breaks 'the last month is this one' $R \
  'day_of_number(day_number((year, month, 1)) - 1)' \
  'day_of_number(day_number((year, month, 1)))'
breaks 'today is the server'\''s day' $G \
  'to_char(now() at time zone b.time_zone, '\''YYYY-MM-DD'\'') from foundation.business b' \
  'to_char(now() at time zone '\''UTC'\'', '\''YYYY-MM-DD'\'') from foundation.business b'
breaks 'the last 90 days are 91' $R \
  '                days_before(today, days - 1),' \
  '                days_before(today, *days),'
breaks 'a line with nothing in it stands there again' $R \
  '            sql.push_str(&format!(" having ({})", kept.join(" or ")));' \
  '            let _ = kept.join(" or ");'
breaks 'a size that sold out goes too' $R \
  '            if !fell_in.is_empty() {' \
  '            if false {'
breaks 'what lies there and did not move goes' $R \
  '            kept.extend(amounts.iter().map(|amount| format!("{amount} <> 0")));' \
  '            kept.extend(amounts.iter().take(0).map(|amount| format!("{amount} <> 0")));'
breaks 'what sold out long ago stands there for ever' $R \
  '        if measure.window != Window::BeforePeriod {' \
  '        if true {'
breaks 'the head from the code though there is a label' $R \
  '.unwrap_or_else(|| made_label(&column.code))' \
  '.filter(|_| false).unwrap_or_else(|| made_label(&column.code))'
breaks 'two heads that read the same' $R \
  '                labels[at] = format!("{plain} ({n})");' \
  '                labels[at] = format!("{plain}"); break;'
breaks 'a customer'\''s name on a report' $G \
  '        ("journal_line", "item") | ("purchase", "sku") => Some((List::Items, ARTICLES)),' \
  '        (_, "party") => Some((List::Items, "select p.code, v.name from kernel.party p join kernel.party_version_seen v on v.business_id = p.business_id and v.party_id = p.id and v.superseded_by_event_id is null where p.business_id = $1::uuid and p.code = any($2)")), ("journal_line", "item") | ("purchase", "sku") => Some((List::Items, ARTICLES)),'
breaks 'an item'\''s name looked up as if it were an article' $G \
  '        ("journal_line", "item") | ("purchase", "sku") => Some((List::Items, ARTICLES)),' \
  '        (_, "item" | "sku") => Some((List::Items, ARTICLES)),'
breaks 'the names for who may not read the list' $G \
  '                .filter(|(list, _)| lists.contains(list))' \
  '                .filter(|_| !lists.is_empty() || true)'
breaks 'the name of a place out of reach' $G \
  '            and (a.org_unit_id is null or foundation.sees_unit(a.org_unit_id))";' \
  '            and (a.org_unit_id is null or true)";'
breaks 'a share times 100, times 100 again, and no word' $H \
  '            if inputs["unit"] == "percent" && (plain.contains("100*") || plain.contains("*100")) {' \
  '            if inputs["unit"] == "percent" && plain.is_empty() {'
breaks 'all of the books, whatever day they begin' $D \
  '    let from = from.filter(|from| asked["all_days"] != true || *from > now);' \
  '    let from = from.filter(|from| asked["all_days"].is_null() || *from > now);'
breaks '100 % where something is left' $D \
  '(false, 100, false) if whole == "99" => "over 99 %".to_string(),' \
  '(false, 100, false) if whole == "9" => "over 99 %".to_string(),'
breaks 'a share without its hundred' $D \
  '    let exact = hundredfold(text);' \
  '    let exact = text.to_string();'
breaks 'a share rounded in the file' $X \
  '                    Cell::number(said::hundredfold(&layout::text(value)))' \
  '                    Cell::number(said::percent(&layout::text(value)).replace(" %", ""))'
breaks 'thousands apart in the file' $X \
  '                Some(_) => Cell::number(said::plain(&layout::text(value))),' \
  '                Some(_) => Cell::number(said::apart(&said::plain(&layout::text(value)))),'
breaks 'the code printed over the name' $P \
  '            let beside = xs[i] + (fonts.width(cell_text, size)? + BESIDE) * scale;' \
  '            let beside = xs[i];'
breaks 'a label of two lines' $M \
  '    perform kernel.invalid(pg_catalog.format('\''%s: a label is one line, without control characters'\'', whose));' \
  '    perform 1;'
breaks 'two measures with one label' $M \
  '    exit when other is null;' \
  '    exit;'
breaks 'another label makes another version' $M \
  "     and was.empty_note is not distinct from nullif(pg_catalog.btrim(r ->> 'empty_note'), '') then" \
  '     and false then'
breaks 'the stock report asks for all days again' $S \
  'period = "last:90d"' \
  'period = "2000-01-01.."'
breaks 'the stock of the first day is not there to sell' $F \
  'expression = "units_sold / (on_hand_start + on_hand_change + units_sold)"' \
  'expression = "units_sold / (on_hand_start - units_received_in)"'

breaks 'nothing is added up' $R \
  '                adds: matches!(measure.aggregate, Aggregate::Sum | Aggregate::Count),' \
  '                adds: false,'
breaks 'two currencies are one sum' $R \
  '            let currency = row["currency"].as_str().filter(|_| by_currency);' \
  '            let currency = None;'
breaks 'decimals of two lengths are added as they stand' $R \
  '        sum = raised(sum, places)?.checked_add(raised(digits, of)?)?;' \
  '        sum = sum.checked_add(digits)?;'
breaks 'the sum is not on the page' $P \
  '    for sum in answer["sums"].as_array().into_iter().flatten() {' \
  '    for sum in answer["none"].as_array().into_iter().flatten() {'
breaks 'the size is not beside the number' $G \
  "              and a.value <> '' and not (lower(a.value) = any" \
  "              and a.value = '' and not (lower(a.value) = any"
breaks 'a size the name has already is said again' $G \
  "              and a.value <> '' and not (lower(a.value) = any" \
  "              and a.value <> '' and (true or lower(a.value) = any"

breaks 'a formula of plus and minus is not added up' $R \
  '                    adds: plus_and_minus(&measure.expression)' \
  '                    adds: measure.expression.is_empty()'
breaks 'a share is added up' $R \
  '    (plain(first) || ["", "0"].contains(first)) && others.iter().all(|term| plain(term))' \
  '    !first.is_empty() || others.iter().all(|term| plain(term))'
breaks 'a period without a last day ends today' $D \
  '        (None, None) => return "All days".to_string(),' \
  '        (None, None) => return format!("All days up to {}", between(now, now)),'
breaks 'all days go to today, whatever day was asked' $D \
  '        (None, Some(to)) => return format!("All days up to {}", between(to, to)),' \
  '        (None, Some(to)) => return format!("All days up to {}", between(to.min(now), to.min(now))),'
breaks 'a period that is not over reads as if it were' $D \
  '    if from <= now && now < to {' \
  '    if from > to {'
breaks 'a long name sets the whole page smaller' $P \
  'const NAME_MOST: f32 = 190.0;' \
  'const NAME_MOST: f32 = 19000.0;'
breaks 'a line break in a name refuses the page' $P \
  '    let name = blanks.split_whitespace().collect::<Vec<_>>().join(" ");' \
  '    let name = if blanks.is_empty() { blanks } else { name.to_string() };'
breaks 'a head over codes is the head of names' $X \
  '    if head["codes"] == true && !answer["names"][code].is_object() {' \
  '    if head["codes"] == 1 {'
breaks 'an upgrade puts the business'\''s own report away' $L \
  '        "report" | "measure" => laid != Laid::Profile,' \
  '        "measure" => laid != Laid::Profile,'
breaks 'an upgrade stops half-way at a measure of the business'\''s own' $L \
  '        "report" | "measure" => laid != Laid::Profile,' \
  '        "report" => laid != Laid::Profile,'
breaks 'a pack that goes takes the business'\''s own report with it' $M \
  "  if by_installer and (not found or held.origin = 'business') then" \
  '  if by_installer and held.code is null then'
breaks 'a share is kept to two places' $M \
  "    r := r || pg_catalog.jsonb_build_object('places', 4);" \
  "    r := r || pg_catalog.jsonb_build_object('places', 2);"
breaks 'the unit stays when the meaning goes' $M \
  '               when was.expression is not distinct from mine.expression and was.aggregate is not distinct from mine.aggregate' \
  '               when was.expression is not distinct from was.expression and was.aggregate is not distinct from mine.aggregate'
breaks 'half a metre is rounded away' $S \
  'places = 4 # half a metre is half a metre, also in the sum' \
  'places = 0'

[ "$matched" -gt 0 ] || { echo "no break holds ONLY=$ONLY" >&2; exit 64; }
if run_tests | grep -qE '^(FAIL |NOBUILD|error: could not compile)'; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks: $caught caught, $missed missed or not run"
[ "$missed" -eq 0 ] && exit 1 || exit 2
