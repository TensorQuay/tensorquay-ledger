#!/usr/bin/env bash
# Tests of the commit guardrails: cases BLD-002 to BLD-007, BLD-018, BLD-019, BLD-028.
# Each test builds a scratch repository that uses this repository's hooks,
# with a stub in place of the check command.
set -u
root="$(cd "$(dirname "$0")/../.." && pwd)"
# A commit hands its own repository, index and author to its hooks through the environment. These tests may be
# run from a hook, and their scratch repositories must not inherit any of it.
unset GIT_DIR GIT_INDEX_FILE GIT_WORK_TREE GIT_PREFIX GIT_AUTHOR_NAME GIT_AUTHOR_EMAIL GIT_AUTHOR_DATE GIT_COMMITTER_NAME GIT_COMMITTER_EMAIL GIT_COMMITTER_DATE
# Everything made here stands in one folder, which goes at the end, also when the tests are stopped half-way.
TMPDIR="$(mktemp -d)" || exit 1; export TMPDIR; trap 'rm -rf "$TMPDIR"' EXIT; trap 'exit 130' INT TERM HUP
pass=0; fail=0
ok() { echo "ok   $1"; pass=$((pass + 1)); }
no() { echo "FAIL $1"; fail=$((fail + 1)); }
# A refusal counts only if the command fails AND says why in the guard's own words,
# so a test cannot pass because of a broken set-up.
expect_refused() {
  local name="$1" why="$2" out
  if out="$("${@:3}" 2>&1)"; then no "$name (it was accepted)"; return; fi
  if echo "$out" | grep -qE "$why"; then ok "$name"; else no "$name (it failed for another reason: $(echo "$out" | tail -1))"; fi
}
expect_accepted() { if "${@:2}" >/dev/null 2>&1; then ok "$1"; else no "$1"; fi; }

scratch() {
  local t; t="$(mktemp -d)"
  git -C "$t" init -q -b main
  git -C "$t" config user.name Test; git -C "$t" config user.email test@example.invalid
  mkdir -p "$t/.githooks" "$t/scripts" "$t/crates/x/src" "$t/verification/M0/evidence"
  cp "$root"/.githooks/* "$t/.githooks/" 2>/dev/null
  cp "$root/scripts/audit-evidence" "$root/scripts/scan-secrets" "$root/scripts/release-gate" "$root/scripts/check-signoff" "$root/scripts/check-stamp" \
    "$t/scripts/" 2>/dev/null
  printf '#!/bin/sh\nexit "${STUB_CHECK:-0}"\n' > "$t/scripts/check"; chmod +x "$t/scripts/check"
  echo "Test <test@example.invalid>" > "$t/.githooks/identity"   # the scratch repository's own project identity
  echo seed > "$t/README.md"; git -C "$t" add -A; git -C "$t" commit -s -q -m "docs: seed" >/dev/null 2>&1
  git -C "$t" config core.hooksPath .githooks   # the hooks start after the seed commit
  echo "$t"
}

change() { echo "line $RANDOM$RANDOM" >> "$1/README.md"; git -C "$1" add -A; }
code_change() { mkdir -p "$1/crates/x/src"; echo "pub fn f$RANDOM$RANDOM() {}" >> "$1/crates/x/src/lib.rs"; git -C "$1" add -A; }

# BLD-002: a commit while the check fails is refused
t="$(scratch)"; change "$t"
expect_refused "BLD-002 a commit while the check fails is refused" "refused: the check failed" env STUB_CHECK=1 git -C "$t" commit -s -m "docs: change"
change "$t"
expect_accepted "BLD-002 a commit is accepted when the check passes" git -C "$t" commit -s -m "docs: change"

# BLD-003: code without a verification report is refused
t="$(scratch)"; code_change "$t"
expect_refused "BLD-003 code without a Verified-by line is refused" "refused: code changed without" git -C "$t" commit -s -m "feat: add a"
git -C "$t" reset -q --hard; code_change "$t"
expect_refused "BLD-003 a Verified-by line naming a missing report is refused" "refused: verification report .* is not in the repository" \
  git -C "$t" commit -s -m "feat: add a" -m "Verified-by: verification/M0/none.md"
git -C "$t" reset -q --hard; code_change "$t"
echo "# report" > "$t/verification/M0/x.md"; git -C "$t" add -A
expect_accepted "BLD-003 code with its report is accepted" \
  git -C "$t" commit -s -m "feat: add a" -m "Verified-by: verification/M0/x.md"
change "$t"
expect_accepted "BLD-003 a change to documents needs no report" git -C "$t" commit -s -m "docs: change"

# BLD-004: attribution lines, loose messages and private paths are refused
t="$(scratch)"; change "$t"
attribution="Co-Autho""red-By: Someone <someone@example.invalid>"
expect_refused "BLD-004 a message with an attribution line is refused" "refused: attribution lines" git -C "$t" commit -s -m "docs: change" -m "$attribution"
git -C "$t" reset -q --hard; change "$t"
expect_refused "BLD-004 a message that is not conventional is refused" "refused: the first line must be" git -C "$t" commit -s -m "changed things"
git -C "$t" reset -q --hard
private="/ho""me/someone/notes.txt"
echo "see $private" >> "$t/README.md"; git -C "$t" add -A
expect_refused "BLD-004 a staged file with a private path is refused" "refused: .* holds a private path" git -C "$t" commit -s -m "docs: change"

# BLD-004: a name on the local list of private names is refused, in a clone and in a worktree, where .git is a file and
# the list is in the common folder
t="$(scratch)"; name="zz-private""-name-zz"; echo "$name" > "$t/.git/info/guard-deny"
w="$t.worktree"; git -C "$t" worktree add -q "$w" -b side >/dev/null 2>&1
for d in "$t" "$w"; do
  where=clone; [ "$d" = "$w" ] && where=worktree
  echo "about $name" >> "$d/README.md"; git -C "$d" add -A
  expect_refused "BLD-004 a staged file holding a private name is refused ($where)" "refused: .* holds a name on the local deny list" \
    git -C "$d" commit -s -m "docs: change"
  git -C "$d" reset -q --hard; change "$d"
  expect_refused "BLD-004 a message holding a private name is refused ($where)" "refused: the message holds a name on the local deny list" \
    git -C "$d" commit -s -m "docs: about $name"
  git -C "$d" reset -q --hard
done

# BLD-005: evidence changed after it was hashed fails the audit, which names the file
t="$(scratch)"; printf 'run output\n# ----\n# exit code: 0\n' > "$t/verification/M0/evidence/a.green.log"
( cd "$t/verification/M0" && sha256sum evidence/a.green.log > MANIFEST.sha256 )
git -C "$t" add -f verification
expect_accepted "BLD-005 untouched evidence passes the audit" bash -c "cd '$t' && scripts/audit-evidence"
echo "edited" >> "$t/verification/M0/evidence/a.green.log"
out="$(cd "$t" && scripts/audit-evidence 2>&1)"; code=$?
if [ $code -ne 0 ] && echo "$out" | grep -q "a.green.log"; then ok "BLD-005 changed evidence fails the audit and is named"; else no "BLD-005 changed evidence fails the audit and is named"; fi
printf 'stray\n# ----\n# exit code: 0\n' > "$t/verification/M0/evidence/b.green.log"; ( cd "$t/verification/M0" && sha256sum evidence/a.green.log > MANIFEST.sha256 )
expect_refused "BLD-005 an evidence file missing from the manifest fails the audit" "audit: evidence file not in the manifest" bash -c "cd '$t' && scripts/audit-evidence"

t="$(scratch)"; printf 'run output\n# ----\n# exit code: 0\n' > "$t/verification/M0/evidence/c.green.log"
( cd "$t/verification/M0" && sha256sum evidence/c.green.log > MANIFEST.sha256 )
expect_refused "BLD-005 evidence that git does not track fails the audit" "audit: evidence file is not tracked" bash -c "cd '$t' && scripts/audit-evidence"
git -C "$t" add -f verification
expect_accepted "BLD-005 the same evidence passes once it is tracked" bash -c "cd '$t' && scripts/audit-evidence"

# BLD-008: the name of an evidence file must tell the truth, and a run may be cited while it is captured
t="$(scratch)"; printf 'output\n# ----\n# exit code: 1\n' > "$t/verification/M0/evidence/d.green.log"
( cd "$t/verification/M0" && sha256sum evidence/d.green.log > MANIFEST.sha256 ); git -C "$t" add -f verification
expect_refused "BLD-008 a log named green that records a failure fails the audit" "audit: .*d.green.log is named green but records exit code 1" bash -c "cd '$t' && scripts/audit-evidence"
t="$(scratch)"; printf 'output\n# ----\n# exit code: 0\n' > "$t/verification/M0/evidence/e.red.log"
( cd "$t/verification/M0" && sha256sum evidence/e.red.log > MANIFEST.sha256 ); git -C "$t" add -f verification
expect_refused "BLD-008 a log named red that records a pass fails the audit" "audit: .*e.red.log is named red but records exit code 0" bash -c "cd '$t' && scripts/audit-evidence"
t="$(scratch)"; cp "$root/scripts/verify" "$root/scripts/term-shot" "$t/scripts/"
printf '# report\n\nSee `evidence/whole.green.log` and `evidence/whole.green.png`.\n' > "$t/verification/M0/r.md"; git -C "$t" add -f verification
expect_refused "BLD-008 a report that names evidence which does not exist fails the audit" "audit: .* names missing evidence" bash -c "cd '$t' && scripts/audit-evidence"
expect_accepted "BLD-008 the run being captured may be named by its report" bash -c "cd '$t' && scripts/verify M0 whole green -- scripts/audit-evidence"

# BLD-009: no secret and no secret-looking file can be committed; the history is checked too.
# Every secret below is put together here from pieces, so that this file holds none.
secret_commit() { # name, file name, content
  local t; t="$(scratch)"
  printf '%s\n' "$3" > "$t/$2"; git -C "$t" add -f "$2"
  expect_refused "BLD-009 $1 is refused" "secret scan: " git -C "$t" commit -s -m "docs: change"
}
secret_commit "a private key" notes.md "-----BEG""IN RSA PRIV""ATE KEY-----"
secret_commit "a cloud access key id" notes.md "key id AK""IA""ABCDEFGHIJKLMNOP"
secret_commit "a hosting token" notes.md "token gh""p_""abcdefghijklmnopqrstuvwxyz0123456789"
secret_commit "a password written out" config.toml "pass""word = \"S3cretValue99\""
secret_commit "an api key written out" config.toml "api""_key: abcd1234efgh5678"
secret_commit "a password in capitals, as a settings file writes it" settings.txt "LEDGER_DB_APP_PASS""WORD=Zq8Lm2Xv9Rt4Bn6Kc1Wd"
secret_commit "a token in capitals" settings.txt "export ACCESS""_TOKEN=\"Zq8Lm2Xv9Rt4Bn6Kc1Wd\""
secret_commit "a credential of Ledger" notes.md "LEDGER_CREDENTIAL=tq""k1_$(printf '0%.0s' {1..32})_$(printf 'a%.0s' {1..64})"
at="@"
secret_commit "a password inside an address" notes.md "see https://deploy:hunter2secret${at}example.invalid/path"
secret_commit "an environment file" .env "MODE=test"
secret_commit "a key file" deploy.pem "not even a real key"
t="$(scratch)"; printf 'Set your pass''word in the service configuration.\npass''word = "<your pass''word>"\nidempotency key: abc\n' > "$t/guide.md"; git -C "$t" add -A
expect_accepted "BLD-009 words about secrets, and a placeholder, are accepted" git -C "$t" commit -s -m "docs: guide"
# an old commit that held a secret, removed since: the tree is clean, the history is not
t="$(scratch)"; printf 'token gh''p_''abcdefghijklmnopqrstuvwxyz0123456789\n' > "$t/old.md"; git -C "$t" add -A
git -C "$t" -c core.hooksPath=/dev/null commit -q -m "docs: an old mistake" >/dev/null 2>&1
git -C "$t" rm -q old.md; git -C "$t" -c core.hooksPath=/dev/null commit -q -m "docs: remove it" >/dev/null 2>&1
expect_accepted "BLD-009 the tree is clean after the secret is removed" bash -c "cd '$t' && scripts/scan-secrets --tree"
expect_refused "BLD-009 the history still holds it, and the history scan says so" "secret scan: " bash -c "cd '$t' && scripts/scan-secrets --history"

# BLD-010: commits made in a maintainer's clone carry the project's identity, and the check before publishing reads
# every commit
t="$(scratch)"; change "$t"
git -C "$t" config ledger.maintainer true
git -C "$t" config user.email other@example.invalid
expect_refused "BLD-010 a commit under another identity is refused" "refused: this commit would be made as" git -C "$t" commit -s -m "docs: change"
git -C "$t" config user.email test@example.invalid
expect_accepted "BLD-010 the same commit under the project's identity is accepted" git -C "$t" commit -s -m "docs: change"
echo "zz-no-such-name-zz" > "$t/.git/info/guard-deny"
expect_accepted "BLD-010 the check before publishing passes when every commit carries the identity" bash -c "cd '$t' && scripts/scan-secrets --publish-check"
change "$t"; git -C "$t" -c core.hooksPath=/dev/null -c user.email=stranger@example.invalid commit -q -m "docs: by someone else" >/dev/null 2>&1
expect_refused "BLD-010 the check before publishing fails on a commit by another identity" "secret scan: .* commit.* another author or committer" bash -c "cd '$t' && scripts/scan-secrets --publish-check"

# BLD-010: outside a maintainer's clone, a contributor commits under their own name
t="$(scratch)"; change "$t"
git -C "$t" config user.name Contributor; git -C "$t" config user.email contributor@example.org
expect_accepted "BLD-010 outside a maintainer's clone, a contributor's own identity is accepted" \
  git -C "$t" commit -s -m "docs: change"

# BLD-018: every commit is signed off by its author (the DCO)
t="$(scratch)"; change "$t"
expect_refused "BLD-018 a commit without a sign-off is refused" "refused: the commit is not signed off by its author" \
  git -C "$t" commit -m "docs: change"
expect_refused "BLD-018 a sign-off by someone else than the author is refused" "refused: the commit is not signed off by its author" \
  git -C "$t" commit -m "docs: change" -m "Signed-off-by: Someone <someone@example.org>"
expect_accepted "BLD-018 the author's own sign-off is accepted" git -C "$t" commit -s -m "docs: change"
base="$(git -C "$t" rev-parse HEAD)"
change "$t"; git -C "$t" -c core.hooksPath=/dev/null commit -q -m "docs: unsigned" >/dev/null 2>&1
expect_refused "BLD-018 a range with a commit its author did not sign off is refused, naming it" \
  "check-signoff: .* docs: unsigned is not signed off by its author" bash -c "cd '$t' && scripts/check-signoff $base..HEAD"
git -C "$t" reset -q --hard "$base"; change "$t"
git -C "$t" -c core.hooksPath=/dev/null commit -q -m "docs: signed by another" -m "Signed-off-by: Someone <someone@example.org>" >/dev/null 2>&1
expect_refused "BLD-018 a range with a commit signed off by someone else than its author is refused" \
  "check-signoff: .* docs: signed by another is not signed off by its author" bash -c "cd '$t' && scripts/check-signoff $base..HEAD"
git -C "$t" reset -q --hard "$base"; change "$t"; git -C "$t" commit -s -q -m "docs: signed" >/dev/null 2>&1
expect_accepted "BLD-018 a range whose every commit is signed off by its author passes" \
  bash -c "cd '$t' && scripts/check-signoff $base..HEAD"
expect_refused "BLD-018 check-signoff without a range is refused with its usage" "usage: scripts/check-signoff" \
  bash -c "cd '$t' && scripts/check-signoff"
echo "zz-no-such-name-zz" > "$t/.git/info/guard-deny"
change "$t"; git -C "$t" -c core.hooksPath=/dev/null -c user.name=Contributor -c user.email=contributor@contrib.test \
  commit -q -s -m "docs: a contribution" >/dev/null 2>&1
expect_accepted "BLD-018 the check before publishing accepts a contributor's commit signed off by its author" \
  bash -c "cd '$t' && scripts/scan-secrets --publish-check"
change "$t"; git -C "$t" -c core.hooksPath=/dev/null -c user.name=Other -c user.email=other@contrib.test \
  commit -q -m "docs: not signed" >/dev/null 2>&1
expect_refused "BLD-018 and still refuses one its author did not sign off" "secret scan: .* commit.* another author or committer" \
  bash -c "cd '$t' && scripts/scan-secrets --publish-check"

# BLD-006: the capped wrapper sets the limits
out="$(LEDGER_BUILD_JOBS=3 LEDGER_JOBS=verify LEDGER_MEM_MAX=2G "$root/scripts/capped" sh -c 'echo "jobs=$CARGO_BUILD_JOBS"; cat "/sys/fs/cgroup$(cut -d: -f3 /proc/self/cgroup)/memory.max"' 2>/dev/null)"
if echo "$out" | grep -q "jobs=3"; then ok "BLD-006 the capped wrapper limits parallel jobs"; else no "BLD-006 the capped wrapper limits parallel jobs"; fi
if echo "$out" | grep -q "^2147483648$"; then ok "BLD-006 the capped wrapper limits memory"; else no "BLD-006 the capped wrapper limits memory"; fi

# BLD-019: a commit of the code that has just passed the whole check runs only the records' checks; anything else runs it all
stamped() { # a scratch repository with the real scripts/check, and stubs that say what ran
  local t; t="$(scratch)"
  cp "$root/scripts/check" "$t/scripts/check"
  printf '#!/bin/sh\necho whole >> "$(git rev-parse --absolute-git-dir)/ran"\nexit "${STUB_CHECK:-0}"\n' > "$t/scripts/check-whole"
  printf '#!/bin/sh\necho records >> "$(git rev-parse --absolute-git-dir)/ran"\n' > "$t/scripts/check-break-anchors"
  chmod +x "$t/scripts/check-whole" "$t/scripts/check-break-anchors"; mkdir -p "$t/docs/design/test-cases" "$t/docs/decisions"
  git -C "$t" add -A; git -C "$t" -c core.hooksPath=/dev/null commit -s -q -m "build: stubs" >/dev/null 2>&1; echo "$t"
}
ran() { cat "$1/.git/ran" 2>/dev/null | tr '\n' ' '; rm -f "$1/.git/ran"; }
checked() { ( cd "$1" && scripts/check ) >/dev/null 2>&1; ran "$1" >/dev/null; }  # the whole check, before the commit
report() { echo "# report $RANDOM" > "$1/verification/M0/x.md"; echo "log $RANDOM" > "$1/verification/M0/evidence/x.txt"
  ( cd "$1/verification/M0" && sha256sum evidence/x.txt > MANIFEST.sha256 ); echo "page $RANDOM" >> "$1/docs/design/m9-page.md"; git -C "$1" add -A; }
commit() { git -C "$1" commit -s -m "feat: add a" -m "Verified-by: verification/M0/x.md" >/dev/null 2>&1; }
says() { local got; got="$(ran "$2")"; if [ "$got" = "$3" ]; then ok "BLD-019 $1"; else no "BLD-019 $1 (ran: ${got:-nothing})"; fi; }

t="$(stamped)"; code_change "$t"; checked "$t"; report "$t"; commit "$t"
says "the code just checked, with its report, runs the records' checks only" "$t" "records "
t="$(stamped)"; code_change "$t"; report "$t"; commit "$t"
says "code never checked runs the whole check" "$t" "whole "
t="$(stamped)"; code_change "$t"; checked "$t"; code_change "$t"; report "$t"; commit "$t"
says "code changed after its check runs the whole check" "$t" "whole "
t="$(stamped)"; code_change "$t"; checked "$t"; report "$t"; echo loose > "$t/crates/x/loose.rs"; commit "$t"
says "a file git doesn't know runs the whole check" "$t" "whole "
t="$(stamped)"; code_change "$t"; checked "$t"; report "$t"; echo "// more" >> "$t/crates/x/src/lib.rs"; commit "$t"
says "a file that differs from the index runs the whole check" "$t" "whole "
t="$(stamped)"; code_change "$t"; checked "$t"; report "$t"; echo "case" > "$t/docs/design/test-cases/a.md"; git -C "$t" add -A; commit "$t"
says "a changed case, which a test reads, runs the whole check" "$t" "whole "
t="$(stamped)"; code_change "$t"; checked "$t"; report "$t"; echo "row" > "$t/docs/design/DEPENDENCIES.md"; git -C "$t" add -A; commit "$t"
says "a changed crate table, which a check reads, runs the whole check" "$t" "whole "
t="$(stamped)"; code_change "$t"; checked "$t"; report "$t"; sed -i "s/^[0-9]*/$(( $(date +%s) - 7300 ))/" "$t/.git/ledger-check-stamp"; commit "$t"
says "a check older than two hours is run again" "$t" "whole "
t="$(stamped)"; code_change "$t"; checked "$t"; ( cd "$t" && STUB_CHECK=1 scripts/check ) >/dev/null 2>&1; ran "$t" >/dev/null; report "$t"; commit "$t"
says "a check that failed since forgets the one that passed" "$t" "whole "
# the same code in two worktrees: the stamp of the one says nothing of the other
t="$(stamped)"; checked "$t"; git -C "$t" worktree add -q "$t-w" -b other >/dev/null 2>&1
if ( cd "$t" && scripts/check-stamp fresh ) >/dev/null 2>&1 && ! ( cd "$t-w" && scripts/check-stamp fresh ) >/dev/null 2>&1
then ok "BLD-019 another worktree's check does not count"; else no "BLD-019 another worktree's check does not count"; fi
if grep -rnE '(docs/design/m[0-9][A-Za-z0-9_-]*\.md|docs/decisions/[0-9]|verification/M[0-9]+/[A-Za-z0-9_-]+\.md)' "$root"/crates/*/src "$root"/crates/*/tests \
  "$root"/scripts/check-* "$root/scripts/tests/tools_test.sh" 2>/dev/null | grep -vE '^[^:]+:[0-9]+:[[:space:]]*(//|#|--|\*)' | grep -qE 'include_str|read|open|cat |grep |root'
then no "BLD-019 no test reads a record"; else ok "BLD-019 no test reads a record"; fi

# BLD-007: the capture tool keeps the whole run, hides private paths, and knows red from green
t="$(scratch)"; cp "$root/scripts/verify" "$root/scripts/term-shot" "$t/scripts/"
( cd "$t" && scripts/verify M9 probe green -- sh -c 'echo "home is $HOME"; echo "here is $(pwd)"; echo marker-line' ) >/dev/null 2>&1
log="$t/verification/M9/evidence/probe.green.log"
if grep -q "marker-line" "$log" 2>/dev/null && grep -q "exit code: 0" "$log"; then ok "BLD-007 the run and its exit code are kept"; else no "BLD-007 the run and its exit code are kept"; fi
if grep -q "$HOME" "$log" 2>/dev/null || grep -q "$t" "$log" 2>/dev/null; then no "BLD-007 no private path is kept"; else ok "BLD-007 no private path is kept"; fi
# the command line written at the head of the log is cleaned too, not only the output
( cd "$t" && scripts/verify M9 probe5 green -- echo "$HOME/notes.txt" "$t/cases" "${TMPDIR:-/tmp}/scratch" ) >/dev/null 2>&1
head5="$(grep '^# command:' "$t/verification/M9/evidence/probe5.green.log" 2>/dev/null)"
if [ -n "$head5" ] && ! echo "$head5" | grep -q "$HOME" && ! echo "$head5" | grep -q "$t" && echo "$head5" | grep -q '<tmp>/scratch'; then ok "BLD-007 the command line at the head of a log holds no private path"; else no "BLD-007 the command line at the head of a log holds no private path"; fi
if ( cd "$t/verification/M9" && sha256sum --quiet -c MANIFEST.sha256 ) >/dev/null 2>&1 && [ -s "$t/verification/M9/evidence/probe.green.png" ]; then ok "BLD-007 a screenshot is made and every file is in the manifest"; else no "BLD-007 a screenshot is made and every file is in the manifest"; fi
expect_refused "BLD-007 a red run that passes is an error" "expected a failing run" bash -c "cd '$t' && scripts/verify M9 probe2 red -- true"
expect_accepted "BLD-007 a red run that fails is recorded" bash -c "cd '$t' && scripts/verify M9 probe3 red -- false"

# BLD-014: before publishing, the history holds no private path, no e-mail address but the project's and the example
# domains, and no phone number outside the fixtures' made-up ranges
t="$(scratch)"; echo "zz-no-such-name-zz" > "$t/.git/info/guard-deny"
printf 'contact dev@tensorquay.com or alice@example.com, test@example.invalid\nphone +65 8000 0001, +65 9000 0042\n' >> "$t/README.md"
git -C "$t" add -A; git -C "$t" commit -s -q -m "docs: fixtures" >/dev/null 2>&1
expect_accepted "BLD-014 the project's address, the example domains and the made-up numbers pass" bash -c "cd '$t' && scripts/scan-secrets --publish-check"
plant() { # the scratch repository, a line to commit
  echo "$2" >> "$1/README.md"; git -C "$1" add -A; git -C "$1" -c core.hooksPath=/dev/null commit -q -m "docs: a line" >/dev/null 2>&1
}
t2="$(scratch)"; echo "zz-no-such-name-zz" > "$t2/.git/info/guard-deny"; plant "$t2" "see /ho""me/someone/notes.txt"   # split, so that this file holds no private path itself
expect_refused "BLD-014 a private path in the history is refused" "secret scan: .*private path" bash -c "cd '$t2' && scripts/scan-secrets --publish-check"
t2="$(scratch)"; echo "zz-no-such-name-zz" > "$t2/.git/info/guard-deny"; plant "$t2" "ask someone@shop"".test"   # built at run time, so that no address is in this file
expect_refused "BLD-014 another e-mail address in the history is refused" "secret scan: .*e-mail address" bash -c "cd '$t2' && scripts/scan-secrets --publish-check"
t2="$(scratch)"; echo "zz-no-such-name-zz" > "$t2/.git/info/guard-deny"; plant "$t2" "call +65 9""876 5432"   # built at run time, so that no number is in this file
expect_refused "BLD-014 a real-looking phone number in the history is refused" "secret scan: .*phone number" bash -c "cd '$t2' && scripts/scan-secrets --publish-check"
t2="$(scratch)"; echo "zz-no-such-name-zz" > "$t2/.git/info/guard-deny"; plant "$t2" "a hash 6581084217 and a time 6605-7051"
expect_accepted "BLD-014 digits without a country code are not taken for a phone number" bash -c "cd '$t2' && scripts/scan-secrets --publish-check"
t2="$(scratch)"; echo "secret-team-name" > "$t2/.git/info/guard-deny"; plant "$t2" "made by secret-team-name"
w="$(mktemp -d)"; rmdir "$w"; git -C "$t2" worktree add -q "$w" -b side >/dev/null 2>&1
expect_refused "BLD-014 the list of private names is read in a worktree too" "secret scan: .*name on this machine's list" bash -c "cd '$w' && scripts/scan-secrets --publish-check"

# BLD-015: the release gate names each piece that is missing, and passes when all are there
public() { # a scratch repository with every file a public project needs
  local r="$1"
  printf '                                 Apache License\n                           Version 2.0, January 2004\n' > "$r/LICENSE"
  for f in CONTRIBUTING.md SECURITY.md CODE_OF_CONDUCT.md; do echo "# $f" > "$r/$f"; done
  mkdir -p "$r/.github/ISSUE_TEMPLATE" "$r/docs"
  echo "# a problem" > "$r/.github/ISSUE_TEMPLATE/problem.md"; echo "# a change" > "$r/.github/pull_request_template.md"
  echo "| Status | v1 in progress: the foundation is built. |" > "$r/docs/PRD.md"
  echo "zz-no-such-name-zz" > "$r/.git/info/guard-deny"
  git -C "$r" add -A; git -C "$r" commit -s -q -m "docs: public files" >/dev/null 2>&1
}
t="$(scratch)"; public "$t"
expect_accepted "BLD-015 the gate passes with every public file, the licence and a true status line" bash -c "cd '$t' && scripts/release-gate --no-install"
for missing in CONTRIBUTING.md SECURITY.md CODE_OF_CONDUCT.md .github/pull_request_template.md; do
  t="$(scratch)"; public "$t"; git -C "$t" rm -q "$missing"; git -C "$t" commit -s -q -m "docs: remove" >/dev/null 2>&1
  expect_refused "BLD-015 the gate names $missing when it is missing" "release gate: .*$missing" bash -c "cd '$t' && scripts/release-gate --no-install"
done
t="$(scratch)"; public "$t"; git -C "$t" rm -rq .github/ISSUE_TEMPLATE; git -C "$t" commit -s -q -m "docs: remove" >/dev/null 2>&1
expect_refused "BLD-015 the gate names the missing issue templates" "release gate: .*issue template" bash -c "cd '$t' && scripts/release-gate --no-install"
t="$(scratch)"; public "$t"; echo "MIT License" > "$t/LICENSE"; git -C "$t" commit -s -qam "docs: licence" >/dev/null 2>&1
expect_refused "BLD-015 the gate refuses a licence other than Apache-2.0" "release gate: .*licen" bash -c "cd '$t' && scripts/release-gate --no-install"
t="$(scratch)"; public "$t"; printf '                                 Apache License\n                           Version 1.1, 2000\n' > "$t/LICENSE"; git -C "$t" commit -s -qam "docs: licence" >/dev/null 2>&1
expect_refused "BLD-015 the gate refuses an Apache licence of another version" "release gate: .*licen" bash -c "cd '$t' && scripts/release-gate --no-install"
t="$(scratch)"; public "$t"; echo "| Status | Draft v0.1 for the founder's review. No code exists yet. |" > "$t/docs/PRD.md"; git -C "$t" commit -s -qam "docs: prd" >/dev/null 2>&1
expect_refused "BLD-015 the gate refuses the PRD's stale status line" "release gate: .*status line" bash -c "cd '$t' && scripts/release-gate --no-install"
t="$(scratch)"; public "$t"; plant "$t" "ask someone@shop"".test"   # built at run time, so that no address is in this file
expect_refused "BLD-015 the gate fails when the publish check fails" "release gate: .*publish check" bash -c "cd '$t' && scripts/release-gate --no-install"

# the end-to-end run is the gate's too: a stand-in for it here, as it needs an install
t="$(scratch)"; public "$t"; printf '#!/bin/sh\n[ "$*" = "--from b7b9d00" ] && [ ! -e fails ]\n' > "$t/scripts/end-to-end"; chmod +x "$t/scripts/end-to-end"
expect_accepted "BLD-025 the gate passes when the end-to-end run holds, the upgrade with it" bash -c "cd '$t' && scripts/release-gate"
touch "$t/fails"
expect_refused "BLD-025 the gate refuses when the end-to-end run doesn't hold" "release gate: .*end-to-end run" bash -c "cd '$t' && scripts/release-gate"
expect_accepted "BLD-025 a gate without the run says that it was left out" bash -c "cd '$t' && scripts/release-gate --no-install | grep -q 'left out (--no-install)'"

# BLD-028: a commit hands its repository and its index to its hooks, and the whole check runs in one. A test that makes a
# repository of its own must not write into them (found when a commit was refused and its index stood empty)
t="$(scratch)"; ( cd "$t" && echo one > a && git add -A && git ls-files -s > "$TMPDIR/index.before" )
for f in "$root"/scripts/tests/*_test.sh; do
  grep -qE 'git (-C "[^"]*" )?init' "$f" || continue
  name="$(basename "$f")"
  if grep -qE '^unset GIT_DIR GIT_INDEX_FILE' "$f"; then ok "BLD-028 $name leaves a commit's repository out"; else no "BLD-028 $name leaves a commit's repository out"; fi
  [ "$name" = break_again_test.sh ] || continue   # the others take minutes; the line above holds for them
  ( cd "$t" && GIT_DIR="$t/.git" GIT_INDEX_FILE="$t/.git/index" "$f" ) >/dev/null 2>&1
  if ( cd "$t" && git ls-files -s | cmp -s - "$TMPDIR/index.before" ); then ok "BLD-028 $name, run in a commit, leaves its index as it was"
  else no "BLD-028 $name, run in a commit, leaves its index as it was"; fi
done

echo "guard tests: $pass passed, $fail failed"
[ $fail -eq 0 ]
