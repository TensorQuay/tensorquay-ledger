#!/usr/bin/env bash
# The fix of the approval page's forms (found by M7's hand check, 14 Dec), tested: each line below breaks, on purpose,
# the promise that a browser's own forms are taken and another site's are not (case APR-016, with APR-012). Every
# break must make at least one test of crates/ledgerd/tests/approval_page.rs fail. The file is restored after each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the file it changes
# (about five minutes):
#   verification/M7/fix-page-origin-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
[ -f "$root/.dev/local.env" ] && . "$root/.dev/local.env"
P=crates/ledgerd/src/page.rs
files="$P"
for f in $files; do
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
# not `cargo test -q`: it prints no "test <name> ... FAILED" line (found in M5, task 1)
run_rust() {
  if ! scripts/capped cargo build -q -p tql >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p ledgerd --test approval_page --no-run >/dev/null 2>&1; then echo "NOBUILD"; return; fi
  scripts/capped cargo test -p ledgerd --test approval_page --no-fail-fast 2>&1 | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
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

runner=rust
breaks "the page answers no-referrer again (a browser's own forms come as Origin: null)" $P \
  '        HeaderValue::from_static("same-origin"),' '        HeaderValue::from_static("no-referrer"),'
breaks "a form with Origin: null is taken as the page's own" $P \
  '    origin == "null" || named != host' '    origin != "null" && named != host'
breaks "the Origin is not looked at" $P \
  '    let Some(origin) = headers.get(header::ORIGIN).and_then(|v| v.to_str().ok()) else {' \
  '    let Some(origin) = None::<&str> else {'

echo "caught $caught, missed $missed"
[ "$missed" -eq 0 ] && exit 1 || exit 2
