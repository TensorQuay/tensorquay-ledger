#!/usr/bin/env bash
# The tests of M7's task 8d tested: each line below breaks, on purpose, a promise of the report's page, its CSV, the
# measures' kinds in the answer, report.render at the gate, the seam or tql (design m7-shared-services.md, "Task 8d:
# what reading the code settled"; EXD-008). A break of the page or the CSV is tested by ledger-services' unit tests; of
# the measures' kinds and report.render by the gate's tests; of the seam and tql by the report pages tests through the
# real service. Every break must make at least one of them fail. The files are restored after each.
#
# Run from the root of the repository, with Docker and the development database up, and nothing unstaged in the files
# it changes:
#   CARGO_INCREMENTAL=0 verification/M7/T8d-report-page-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
[ -f "$root/.dev/local.env" ] && . "$root/.dev/local.env"
P=crates/ledger-services/src/exports/page.rs
X=crates/ledger-services/src/exports/mod.rs
L=crates/ledger-services/src/lib.rs
K=crates/ledger-control/src/reports.rs
R=crates/ledger-gate/src/reports.rs
T=crates/tql/src/main.rs
W=crates/ledger-services/src/exports/said.rs
files="$P $X $L $K $R $T $W"
for f in $files; do
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
# not `cargo test -q`: it prints no "test <name> ... FAILED" line (found in M5, task 1)
run_unit() {
  if ! scripts/capped cargo test -q -p ledger-services --lib --no-run >/dev/null 2>&1; then echo "NOBUILD"; return; fi
  scripts/capped cargo test -p ledger-services --lib --no-fail-fast 2>&1 | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
}
run_gate() {
  if ! scripts/capped cargo test -q -p ledger-gate --test field_measures --test measures --test reports --test saved_reports --no-run >/dev/null 2>&1; then echo "NOBUILD"; return; fi
  scripts/capped cargo test -p ledger-gate --test measures --test saved_reports --test reports --test field_measures \
    --no-fail-fast 2>&1 | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
}
run_service() {
  if ! scripts/capped cargo test -q -p ledgerd --test report_pages --no-run >/dev/null 2>&1; then echo "NOBUILD"; return; fi
  if ! scripts/capped cargo build -q -p tql >/dev/null 2>&1; then echo "NOBUILD"; return; fi
  scripts/capped cargo test -p ledgerd --test report_pages --no-fail-fast 2>&1 | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
}

missed=0; caught=0
breaks() { # description, file, the text as it is (one line), the text broken; run by $runner
  local what="$1" src="$2" from="$3" to="$4" out failed
  if [ "$(grep -cF -- "$from" "$src")" != 1 ]; then echo "NOT RUN  $what (the text to break is not there exactly once)"; missed=$((missed+1)); return; fi
  FROM="$from" TO="$to" perl -0pi -e 's/\Q$ENV{FROM}\E/$ENV{TO}/' "$src"
  if git diff --quiet -- "$src"; then echo "NOT RUN  $what (the break changed nothing)"; missed=$((missed+1)); return; fi
  out="$(run_$runner)"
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

# --- the licence check (the tools' tests, BLD-017) --------------------------------------------------------------------

# --- the page (ledger-services' unit tests) ---------------------------------------------------------------------------
runner=unit
breaks "a page of a part" $P \
  '    if answer["more"] == true {' \
  '    if answer["more"] == "never" {'
breaks "rows past the page's bottom" $P \
  '    if y - leading * rows.len() as f32 - sums_room - notes_room < bottom {' \
  '    if false {'
breaks "columns past the floor drawn" $P \
  '    if size * scale < FLOOR {' \
  '    if false {'
breaks "money in minor units on the page" $P \
  '        return alone(shown(minor, &currency));' \
  '        return alone(minor.to_string());'
breaks "money in another currency's decimals on the page" $P \
  '        return alone(shown(minor, &currency));' \
  '        return alone(shown(minor, "SGD"));'
breaks "money without thousands apart on the page" $P \
  '        return alone(shown(minor, &currency));' \
  '        return alone(shown(minor, &currency).replace(",", ""));'
breaks "the heads out of the columns' order" $P \
  '    let heads: Vec<String> = columns.iter().map(|code| label_of(answer, code)).collect();' \
  '    let heads: Vec<String> = columns.iter().rev().map(|code| label_of(answer, code)).collect();'
breaks "measures not flush right" $P \
  '                Fit::Right' \
  '                Fit::Smaller'
breaks "as of in UTC" $P \
  '    let when = local(&as_of, offset).unwrap_or(as_of);' \
  '    let when = as_of;'
breaks "a note dropped" $P \
  '    let notes: Vec<String> = answer["notes"]' \
  '    let notes: Vec<String> = answer["no_notes"]'
breaks "the filters dropped" $P \
  '    if !filters.is_empty() {' \
  '    if false {'
breaks "the fields' day dropped" $P \
  '    if let Some(day) = answer["fields_as_of"].as_str().filter(|day| *day != today) {' \
  '    if let Some(day) = answer["fields_day"].as_str().filter(|day| *day != today) {'
breaks "the footer without when" $P \
  '        format!("{name} · {}", made.replacen("Made", "made", 1)),' \
  '        name.to_string(),'
breaks "a saved report without a name titled by its subject" $P \
  '        .or(report["code"].as_str())' \
  '        .or(None)'
breaks "a period open at both ends printed empty" $W \
  '        (None, None) => return "All days".to_string(),' \
  '        (None, None) => return " to ".to_string(),'

# --- the CSV (ledger-services' unit tests) ----------------------------------------------------------------------------
breaks "a file of a part" $X \
  '    if answer["more"] == true {' \
  '    if answer["more"] == "never" {'
breaks "a grouping not guarded" $X \
  '                None => Cell::text(layout::text(value)),' \
  '                None => Cell::number(layout::text(value)),'
breaks "money in minor units in the file" $X \
  '                Some(&"money") => match money_in(code, row)? {' \
  '                Some(&"cash") => match money_in(code, row)? {'
breaks "a money cell guarded" $X \
  '                        Cell::number(format!("{sign}{}", written(minor, &currency)))' \
  '                        Cell::text(format!("{sign}{}", written(minor, &currency)))'
breaks "money in another currency's decimals in the file" $X \
  '                        Cell::number(format!("{sign}{}", written(minor, &currency)))' \
  '                        Cell::number(format!("{sign}{}", written(minor, "SGD")))'
breaks "the sign dropped in the file" $X \
  '                        let sign = if minor < 0 { "-" } else { "" };' \
  '                        let sign = "";'
breaks "a currency guessed for money" $X \
  '    match row["currency"].as_str() {' \
  '    match row["currency"].as_str().or(Some("SGD")) {'

# --- the measures' kinds and report.render (the gate's tests) ---------------------------------------------------------
runner=gate
breaks "money's kind misnamed" $K \
  '            Self::Money => "money",' \
  '            Self::Money => "cash",'
breaks "a business measure without its places" $K \
  '                        places: Some(measure.places),' \
  '                        places: None,'
breaks "the answer's measures without value" $R \
  '                        shown["value"] = json!(kind.word());' \
  '                        shown["kind"] = json!(kind.word());'
breaks "the answer's measures without places" $R \
  '                        shown["places"] = json!(places);' \
  '                        shown["place"] = json!(places);'
breaks "a format neither pdf nor csv taken" $R \
  '        if !matches!(format, "pdf" | "csv") {' \
  '        if !matches!(format, "pdf" | "csv" | "xls") {'
breaks "both code and measures taken" $R \
  '            (false, true) => self.answered(principal, &asked, true).await?,' \
  '            (_, true) => self.answered(principal, &asked, true).await?,'
breaks "a question's input beside a saved report taken" $R \
  '                    .find(|name| !matches!(name.as_str(), "code" | "period"))' \
  '                    .find(|name| !matches!(name.as_str(), "code" | "period" | "group_by"))'
breaks "a file past the export limit" $R \
  '        if format == "csv" && rows > self.export_max_rows as u64 {' \
  '        if format == "never" && rows > self.export_max_rows as u64 {'

# --- the seam and tql (the report pages tests, through the real service) ---------------------------------------------
runner=service
breaks "report.render sent to the gate" $L \
  '        "report.render" => exports::report(gate, principal, inputs).await,' \
  '        "report.render.not" => exports::report(gate, principal, inputs).await,'
breaks "the format swapped" $X \
  '    let made = if inputs.get("format").and_then(Value::as_str) == Some("csv") {' \
  '    let made = if inputs.get("format").and_then(Value::as_str) == Some("pdf") {'
breaks "tql takes no code" $T \
  '        && words[..2] == ["report", "render"]' \
  '        && words[..2] == ["report", "rendered"]'
breaks "tql saves no file" $T \
  '    ["report", "render"],' \
  '    ["report", "rendered"],'

echo
echo "$caught caught, $missed missed or not run"
[ "$missed" = 0 ] && exit 1 || exit 2
