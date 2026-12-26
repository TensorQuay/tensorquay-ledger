#!/usr/bin/env bash
# The tests of M4, task 9, tested: each line below breaks `tql apply -f` or the file of a world in one way, on purpose,
# and the tests of tql, the simulator and the service through tql are run. Every break must make at least one test fail, and keep the code valid, so that it
# fails the test it is for (M2, task 2). The files are restored after each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the files it changes:
#   . .dev/local.env && scripts/dev-db up && verification/M4/T9-apply-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
files="crates/tql/src/main.rs crates/ledger-sim/src/replay.rs crates/ledger-sim/src/main.rs"
for f in $files; do
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
# the break "the words of a step are not quoted" lets a shell read `amount > 500.00` as a redirect: it leaves empty
# files of those names where the tests ran (found in M7, task 6a, when `git add -A` staged them)
restore() { git checkout -q -- $files; rm -f crates/ledgerd/300.00 crates/ledgerd/500.00 crates/ledger-sim/300.00 crates/ledger-sim/500.00; }
trap restore EXIT
# The service's tests run the built tql and ledger-sim: both are rebuilt first.
run_tests() {
  if ! scripts/capped cargo build -p tql -p ledger-sim -p ledgerd >/dev/null 2>&1; then echo "NOBUILD"; return; fi
  scripts/capped cargo test -p tql -p ledger-sim --test tql --test tql_file --no-fail-fast 2>&1
  scripts/capped cargo test -p ledgerd --test apply_file --test first_day --test tql_service --no-fail-fast 2>&1
}


missed=0; caught=0
breaks() { # description, file, the text as it is, the text broken
  local what="$1" src="$2" from="$3" to="$4" out failed
  if [ "$(grep -cF -- "$from" "$src")" != 1 ]; then echo "NOT RUN  $what (the text to break is not there exactly once)"; missed=$((missed+1)); return; fi
  FROM="$from" TO="$to" perl -0pi -e 's/\Q$ENV{FROM}\E/$ENV{TO}/' "$src"
  out="$(run_tests)"
  restore
  # a break that does not build proves nothing
  if grep -qE '^(NOBUILD|error: could not compile)' <<<"$out"; then echo "NOT RUN  $what (the broken code does not build)"; missed=$((missed+1)); return; fi
  failed="$(printf '%s\n' "$out" | grep -E '^test .* \.\.\. FAILED$' | sed -E 's/^test (.*) \.\.\. FAILED$/\1/' | sort -u)"
  if [ -n "$failed" ]; then
    caught=$((caught+1)); echo "CAUGHT   $what: $(printf '%s\n' "$failed" | wc -l) test(s) fail"; printf '%s\n' "$failed" | sed 's/^/           /'
  else
    missed=$((missed+1)); echo "MISSED   $what: no test fails"
  fi
}

# A break must be written on one line: the check that it is there exactly once reads each line as its own pattern.

T=crates/tql/src/main.rs
Q=crates/ledger-sim/src/replay.rs
M=crates/ledger-sim/src/main.rs

breaks "the digest is not the file's" $T \
  '            .take(8)' '            .take(7)'
breaks "a comment line is sent" $T \
  "        if trimmed.is_empty() || trimmed.starts_with('#') {" '        if trimmed.is_empty() {'
breaks "tql's own words are allowed in a file" $T \
  '        OWN_WORDS.contains(first) && (name.len() == 1 || matches!(*first, "apply" | "describe"))' '        OWN_WORDS.contains(first) && name.is_empty()'
breaks "the read status get is taken for tql's own word" $T \
  '        OWN_WORDS.contains(first) && (name.len() == 1 || matches!(*first, "apply" | "describe"))' '        OWN_WORDS.contains(first)'
breaks "a line's own key is not kept" $T \
  '    } else if let Some(at) = words.iter().position(|word| word == "--key") {' '    } else if let Some(at) = words.iter().position(|word| word == "--no-key") {'
breaks "a preview is given a key" $T \
  '    } else if words.iter().any(|word| word == "--dry-run") {' '    } else if words.iter().any(|word| word == "--no-dry-run") {'
breaks "the key is not the line's" $T \
  '        let key = format!("f{digest}-{number}");' '        let key = format!("f{digest}-{}", number + 1);'
breaks "lines are counted from 0" $T \
  '        let number = n + 1;' '        let number = n;'
breaks "a line tql found invalid is reported with a key" $T \
  '                let key = key.filter(|_| stop.code != ErrorCode::Invalid);' '                let key = key.filter(|_| stop.code != ErrorCode::Error);'
breaks "the exit code is the last failure, not the worst" $T \
  '        if worse(exit, worst) {' '        if exit != 0 {'
breaks "an error of the service is not the worst" $T \
  '        _ => 6,' '        _ => 0,'
breaks "a held command is as bad as an invalid one" $T \
  '        3 => 1,' '        3 => 3,'
breaks "--stop-on-error does not stop" $T \
  '        if stop_on_error && exit != 0 {' '        if stop_on_error && exit == 99 {'
breaks "a replay is counted as done" $T \
  '        if reply["replayed"] == true {' '        if reply["replayed"] == "true" {'
breaks "a single quote is never closed" $T \
  "                        Some('\\'') => break," "                        Some('\\u{0}') => break,"
breaks "a backslash inside double quotes keeps itself" $T \
  "                            Some(c @ ('\"' | '\\\\')) => word.push(c)," "                            Some(c @ '\"') => word.push(c),"
breaks "a backslash outside quotes is a plain character" $T \
  "            '\\\\' => {" "            '\\u{1}' => {"
breaks "the table keeps the whole words" $T \
  '            words.chars().take(59).collect::<String>() + "…"' '            words.chars().take(599).collect::<String>() + "…"'
breaks "the counts come first" $T \
  '    shown.push_str(&format!("counts: {}\n", counted.join(", ")));' '    shown.insert_str(0, &format!("counts: {}\n", counted.join(", ")));'
breaks "a report is shown as a plain result" $T \
  '    if name == "apply"' '    if name == "apply!"'
breaks "a word with a space is left plain" $Q \
  '            .all(|c| c.is_ascii_alphanumeric() || "-_.,:=/+@%".contains(c));' '            .all(|c| c.is_ascii_alphanumeric() || "-_.,:=/+@% ".contains(c));'
breaks "a refusal is not marked in the file" $Q \
  '            text.push_str(&format!("# expect: refused by {rule}\n"));' '            text.push_str(&format!("# expect: {rule}\n"));'
breaks "the words of a step are not quoted" $Q \
  '        let words: Vec<String> = step.args.iter().map(|word| shell_word(word)).collect();' '        let words: Vec<String> = step.args.clone();'
breaks "tql-file is not a word of the simulator" $M \
  '        Some("tql-file") => tql_file(&args[1..]).map(|text| {' '        Some("tql-files") => tql_file(&args[1..]).map(|text| {'
# moved by this task into `stopped`, shared by a single command and a file (the text is unchanged; run here again)
breaks "M1 T7: the service away may not be retried" $T \
  'error = error.retry();' 'let _ = &mut error;'

if run_tests | grep -qE '^(test .* \.\.\. FAILED$|NOBUILD|error: could not compile)'; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks caught: $caught; missed: $missed"
[ "$missed" -eq 0 ] || exit 2
exit 1
