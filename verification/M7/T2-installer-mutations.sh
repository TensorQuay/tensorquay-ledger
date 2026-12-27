#!/usr/bin/env bash
# The tests of M7's task 2, tested: each line below breaks, on purpose, a promise of the installer (PCK-003 to PCK-008,
# PCK-013, PCK-014; decision 0012). Then the installer's gate tests and the packs through ledgerd and tql are run. Every
# break must make at least one of them fail. The files are restored after each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the files it changes:
#   verification/M7/T2-installer-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
M=migrations/0037_packs.sql
G=crates/ledger-gate/src/lib.rs
K=crates/ledger-gate/src/packs.rs
I=crates/ledger-services/src/packs/installer.rs
C=crates/ledger-control/src/lib.rs
# the latest definitions of pack.finish (task 4 replaced task 2's) and of pack.begin and pack_made (task 4b)
R=migrations/0039_pack_removal.sql
Z=migrations/0099_kept_permissions.sql
U=migrations/0040_pack_upgrade.sql
files="$Z $M $G $K $I $C $R $U"
for f in $files; do
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
# not `cargo test -q`: it prints no "test <name> ... FAILED" line (found in M5, task 1)
run_tests() {
  if ! scripts/capped cargo build -q -p ledgerd -p tql >/dev/null 2>&1 || \
     ! scripts/capped cargo test -q -p ledger-gate --test installer --no-run >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p ledgerd --test packs --no-run >/dev/null 2>&1; then echo "NOBUILD"; return; fi
  scripts/capped cargo test -p ledger-gate --test installer --no-fail-fast 2>&1 | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
  scripts/capped cargo test -p ledgerd --test packs --no-fail-fast 2>&1 | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
}

missed=0; caught=0
breaks() { # description, file, the text as it is (one line), the text broken
  local what="$1" src="$2" from="$3" to="$4" out failed
  if [ "$(grep -cF -- "$from" "$src")" != 1 ]; then echo "NOT RUN  $what (the text to break is not there exactly once)"; missed=$((missed+1)); return; fi
  FROM="$from" TO="$to" perl -0pi -e 's/\Q$ENV{FROM}\E/$ENV{TO}/' "$src"
  if git diff --quiet -- "$src"; then echo "NOT RUN  $what (the break changed nothing)"; missed=$((missed+1)); return; fi
  out="$(run_tests)"
  restore
  # a break that does not build proves nothing
  if grep -qE '^(NOBUILD|error: could not compile)' <<<"$out"; then echo "NOT RUN  $what (the broken code does not build)"; missed=$((missed+1)); return; fi
  failed="$(printf '%s\n' "$out" | grep -E '^FAIL ' | sed -E 's/^FAIL //' | sort -u)"
  if [ -n "$failed" ]; then
    caught=$((caught+1)); echo "CAUGHT   $what: $(printf '%s\n' "$failed" | wc -l) test(s) fail"; printf '%s\n' "$failed" | sed 's/^/           /'
  else
    missed=$((missed+1)); echo "MISSED   $what: no test fails"
  fi
}

breaks "the service's gate gives the installer leave" $G \
  "            if !self.installer {" "            if false {"
breaks "anyone may run the installer's commands" $G \
  "        if installer_only && principal.kind != \"installer\" {" "        if installer_only && false {"
breaks "the installer's gate opens over any connection" $G \
  "        if !installs {" "        if false {"
breaks "what a pack's step made is not recorded" $G \
  "            kernel_call(&mut tx, sql, made).await?;" "            let _ = (sql, made);"
breaks "a dry run records what it would make" $G \
  "            && !dry_run" "            "
breaks "a key that is not a step's is guessed" $K \
  "        .ok_or_else(not_a_step)?;" "        .unwrap_or(\"account:ODD\");"
breaks "a pack's beginning is taken for an object" $K \
  "    if matches!(command, \"pack.begin\" | \"pack.finish\" | \"pack.retire\") {" "    if false {"
breaks "a pack begins again while it is installed" $U \
  "      perform kernel.invalid(pg_catalog.format('pack %s is %s at version %s', code, held.state, held.version));" "      null;"
breaks "a pack is finished with no install under way" $Z \
  "  if held.state not in ('installing', 'upgrading', 'removing') then" "  if false then"
breaks "an object is recorded for a pack not being installed" $U \
  "  if not found or held.state not in ('installing', 'upgrading') or held.version <> r ->> 'version' then" "  if not found then"
breaks "the installer's rule door takes a business rule" $M \
  "  if coalesce(r ->> 'layer', '') not in ('module', 'country', 'trade') then" "  if false then"
breaks "the service's role is given a pack function" $M \
  "revoke all on function control.begin_pack(jsonb) from public;" "grant execute on function control.begin_pack(jsonb) to ledger_app;"
breaks "a refusal at the preview does not stop the install" $I \
  "            refusals.push(format!(\"{} [{}]: {}\", step.kind, step.code, said(&reply)));" "            let _ = &mut refusals;"
breaks "a pack already installed is installed again" $I \
  "        \"installed\" if same_file => return Err(())," "        \"installed\" if false => return Err(()),"
breaks "a lower version is taken for a higher" $I \
  "            Some(held) if held < manifest.header.version => format!(" "            Some(held) if held > manifest.header.version => format!("
breaks "the installer holds nothing" $C \
  "                resource: \"group:*\".into()," "                resource: \"group:none\".into(),"
breaks "a step does not say which pack it is of" $I \
  "            kind: \"pack\".into()," "            kind: \"other\".into(),"

if run_tests | grep -qE '^(FAIL |NOBUILD|error: could not compile)'; then echo "NOT RESTORED: the tests fail on the code as it is"; exit 3; fi
echo "restored: the tests pass again on the code as it is"
echo "breaks: $caught caught, $missed missed or not run"
[ "$missed" -eq 0 ] && exit 1 || exit 2
