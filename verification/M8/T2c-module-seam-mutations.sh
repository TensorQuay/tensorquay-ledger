#!/usr/bin/env bash
# The module seam (task 2c; cases MOD-001 to MOD-004 and DEP-003; design m8-shop-track.md, section 17), tested: each
# line below breaks, on purpose, one promise of section 17.4: that the catalogue is the gate's, its modules' handlers and
# version in it; that a name is claimed once; that a module's command needs its domain pack; that a module's sections
# load only where it is installed; that modules meet only through the kernel (the crate graph); that a task's kind is
# registered; that one task is open per subject; that a feed consumer's cursor moves only past what it did, and only
# from where it read it; that a module's migration is never changed, and runs after the whole core; that the service
# serves only a database its modules fit; and that no core function reads a module's schema. Four more, from the
# review's answers: a module's command holds its pack's row; a limit on a module's group counts its commands; a feed
# consumer reads with its grant; and, from the early review, a cursor never passes the newest event, two migrate
# runs at once take turns, no module is named core, and a job's personal read is logged. Every break must make at
# least one of the tests named in run_tests fail. The files are restored after each.
#
# Run from the root of the repository, with the development database up and nothing unstaged in the files it changes:
#   verification/M8/T2c-module-seam-mutations.sh
# It exits 1 when every break was caught (the tests failed, as they must), and 2 when a break went unnoticed.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
[ -f "$root/.dev/local.env" ] && . "$root/.dev/local.env"
M=migrations/0060_module_seam.sql
K=crates/ledger-kernel/src/modules.rs
H=crates/ledger-gate/src/handlers/mod.rs
G=crates/ledger-gate/src/module.rs
L=crates/ledger-gate/src/lib.rs
P=crates/ledger-services/src/packs/plan.rs
S=crates/ledgerd/src/serve.rs
SALES=crates/ledger-mod-sales/Cargo.toml
STOCK=crates/ledger-mod-stock/Cargo.toml
files="$M $K $H $G $L $P $S $SALES $STOCK"
for f in $files; do
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $files; }
trap restore EXIT
# a break that does not build proves nothing: it is counted as missed
# not `cargo test -q`: it prints no "test <name> ... FAILED" line (found in M5, task 1)
run_tests() {
  if ! scripts/check-crate-graph >/dev/null 2>&1; then echo "FAIL scripts/check-crate-graph"; fi
  if ! scripts/capped cargo test -q -p ledger-kernel --test module_seam --no-run >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p ledger-gate --test modules --no-run >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p ledger-services --test pack_modules --no-run >/dev/null 2>&1 \
     || ! scripts/capped cargo test -q -p ledgerd --test modules --no-run >/dev/null 2>&1; then
    echo "NOBUILD"; return
  fi
  scripts/capped cargo test -p ledger-kernel --test module_seam --no-fail-fast 2>&1 \
    | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
  scripts/capped cargo test -p ledger-gate --test modules --no-fail-fast 2>&1 \
    | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
  scripts/capped cargo test -p ledger-services --test pack_modules --no-fail-fast 2>&1 \
    | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
  scripts/capped cargo test -p ledgerd --test modules --no-fail-fast 2>&1 \
    | sed -nE 's/^test (.*) \.\.\. FAILED$/FAIL \1/p; /^error: could not compile/p'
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
  failed="$(printf '%s\n' "$out" | grep -E '^FAIL ' | sed -E 's/^FAIL +//' | sort -u)"
  if [ -n "$failed" ]; then
    caught=$((caught+1)); echo "CAUGHT   $what: $(printf '%s\n' "$failed" | wc -l) test(s) fail"; printf '%s\n' "$failed" | sed 's/^/           /'
  else
    missed=$((missed+1)); echo "MISSED   $what: no test fails"
  fi
}

breaks "the catalogue left static: a module's commands not added" $H \
  "                catalogue.commands.push((name, handler));" "                drop((name, handler));"
breaks "the duplicate-name check removed: the later claim wins" $G \
  "        match self.0.get(&(what, name.clone())) {" "        match None::<&String> {"
breaks "module.not-installed not checked" $L \
  "        if let Some(module) = self.catalogue().owner(command)" "        if let Some(module) = None::<&str>"
breaks "a module's section loaded where the module is not installed" $P \
  "            if loads(def.owner) {" "            if true {"
breaks "the registry version leaves out the modules" $H \
  "                .push_str(&format!(\"+{owner}.{}\", module.version()));" "                .push_str(\"\");"
# a second dependency, on its own line after the gate's
WITH_STOCK=$'ledger-gate = { path = "../ledger-gate" }\nledger-mod-stock = { path = "../ledger-mod-stock" }'
WITH_SERVICES=$'ledger-gate = { path = "../ledger-gate" }\nledger-services = { path = "../ledger-services" }'
breaks "ledger-mod-sales made to use ledger-mod-stock" $SALES \
  "ledger-gate = { path = \"../ledger-gate\" }" "$WITH_STOCK"
breaks "ledger-mod-stock made to use ledger-services" $STOCK \
  "ledger-gate = { path = \"../ledger-gate\" }" "$WITH_SERVICES"
breaks "the task kind's foreign key dropped, a check left as true" $M \
  "  foreign key (business_id, kind) references control.task_kind (business_id, kind);" "  check (true);"
breaks "the open-task index dropped (not unique)" $M \
  "create unique index task_open_once on control.task (business_id, kind, subject_key)" "create index task_open_once on control.task (business_id, kind, subject_key)"
breaks "the consumer moves its cursor past the event it failed on" $G \
  "                            gate.move_feed_cursor(name, from, at).await?;" "                            gate.move_feed_cursor(name, from, seq).await?;"
breaks "move_feed_cursor without its compare-and-set" $M \
  "  if now_at <> from_no then" "  if false then"
breaks "a module migration's checksum not compared" $K \
  "                if checksum.as_slice() != migration.checksum.as_ref() {" "                if false {"
breaks "module migrations run before the core's" $K \
  "    let core = migrate(pool).await?;" "    let early = migrate_modules(pool, modules).await?; let core = migrate(pool).await?; let _ = early;"
breaks "the service's schema check ignores the modules" $S \
  "    ledger_kernel::modules_fit(pool, &modules.migrations()).await" "    { let _ = modules; Ok(()) }"
breaks "a core function made to read mod_stock" $M \
  "  select coalesce((select c.last_event_no from control.feed_cursor c" "  select coalesce((select c.last_event_no /* mod_stock */ from control.feed_cursor c"
breaks "the installed check without its for share: a removal does not wait" $M \
  "   for share" "   -- no lock"
breaks "the limits given the core's groups, where a module's command has none" $L \
  "inputs, &|name| {" "inputs, &|name| { return group_of(name);"
breaks "the feed read as the owner, around the job's grant" $G \
  "            let reader = Principal::built_in(\"job\");" "            let reader = Principal::built_in(\"owner\");"
breaks "a feed cursor moved past the newest event" $M \
  "  if to_no > newest then" "  if false then"
breaks "two migrate runs at once without the module migrations' lock" $K \
  "            sqlx::query(\"select pg_advisory_xact_lock(\$1)\")" "            sqlx::query(\"select \$1::bigint\")"
breaks "a module named core taken for one" $G \
  "        claimed.claim(\"module\", \"core\".into(), \"the core\")?;" "        let _ = ();"
breaks "the personal-read log skipped for the job" $L \
  "        if let Some(row) = &row" "        if let Some(row) = &row.as_ref().filter(|_| principal.actor != \"job\")"

echo "caught $caught, missed $missed"
[ "$missed" -eq 0 ] && exit 1 || exit 2
