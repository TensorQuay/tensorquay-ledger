#!/usr/bin/env bash
# Breaks for the Ledger set up in the Agent (M8, task T14c): each line below breaks, on purpose, a promise of scripts/agent-plugin, and at
# least one test of scripts/tests/agent_plugin_test.py must fail. Nothing is built, and no Docker and no Agent is needed.
# Run from the repository's root, with nothing unstaged in the files it changes:
#   verification/M8/agent-plugin-mutations.sh
# Exit 1 = all caught, 2 = some missed, 3 = not restored.
set -u
root="$(git rev-parse --show-toplevel)"; cd "$root"
P=scripts/agent-plugin
I=scripts/install
for f in $P $I; do
  if ! git ls-files --error-unmatch -- "$f" >/dev/null 2>&1; then echo "$f is not known to git: stage it first" >&2; exit 64; fi
  if ! git diff --quiet -- "$f"; then echo "unstaged changes in $f: stage or commit them first" >&2; exit 64; fi
done
restore() { git checkout -q -- $P $I; }
trap restore EXIT
missed=0; caught=0
breaks() { # description, file, the text as it is (one line), the text broken
  local what="$1" src="$2" from="$3" to="$4" failed
  if [ -n "${ONLY-}" ] && [[ "$what" != *"$ONLY"* ]]; then return; fi
  if [ "$(grep -cF -- "$from" "$src")" != 1 ]; then echo "NOT RUN  $what (the text to break is not there exactly once)"; missed=$((missed+1)); return; fi
  FROM="$from" TO="$to" perl -0pi -e 's/\Q$ENV{FROM}\E/$ENV{TO}/' "$src"
  if git diff --quiet -- "$src"; then echo "NOT RUN  $what (the break changed nothing)"; missed=$((missed+1)); return; fi
  # a program that is no Python any more proves nothing
  if [ "$src" = "$P" ] && ! python3 -c 'import ast, sys; ast.parse(open(sys.argv[1]).read())' "$src" 2>/dev/null; then
    restore; echo "NOT RUN  $what (the broken program is not valid)"; missed=$((missed+1)); return
  fi
  failed="$(scripts/tests/agent_plugin_test.py 2>&1 | grep -E '^FAIL ' | sed -E 's/^FAIL //' | sort -u)"
  restore
  if [ -n "$failed" ]; then
    caught=$((caught+1)); echo "CAUGHT   $what: $(printf '%s\n' "$failed" | wc -l) test(s) fail"; printf '%s\n' "$failed" | sed 's/^/           /'
  else
    missed=$((missed+1)); echo "MISSED   $what: no test fails"
  fi
}
breaks 'the connector has a shared key' $P \
  "'auth = { scheme = \"bearer\", required = true }  # each person their own key: no secret_ref, ever'," \
  "'auth = { scheme = \"bearer\", required = true }\\nsecret_ref = \"secrets/ledger\"',"
breaks 'a call without a key is let through' $P \
  'scheme = "bearer", required = true }' \
  'scheme = "bearer", required = false }'
breaks 'every tool of the Ledger is offered' $P \
  'f"tools = {{ allow = {json.dumps(TOOLS)} }}",' \
  '"",'
breaks 'every new task gets the connector' $P \
  '"enabled_by_default = false",' \
  '"enabled_by_default = true",'
breaks 'a shared key that somebody put on it goes by' $P \
  'elif self.conn.get("secret_ref"):' \
  'elif False:'
breaks 'the token is in what the program says' $P \
  'raise Stop("the Agent refused the token: it is wrong, has expired or was revoked")' \
  'raise Stop(f"the Agent refused the token {self.token}: it is wrong, has expired or was revoked")'
breaks 'the token is kept' $P \
  'self.note.update(more)' \
  'self.note.update(more, token=self.agent.token)'
breaks 'the log is shown with what could be a key' $P \
  'lines = [clean(one) for one in docker(' \
  'lines = [one for one in docker('
breaks 'a path in the log is taken for a key' $P \
  'if run[0].startswith("/") and run[0].count("/") > 2 else "..."' \
  'if False else "..."'
breaks 'a key with a stroke in it is shown' $P \
  'if run[0].startswith("/") and run[0].count("/") > 2 else "..."' \
  'if "/" in run[0] else "..."'
breaks 'a token others can read is used' $P \
  'stat.S_IMODE(about.st_mode) & 0o077:' \
  'stat.S_IMODE(about.st_mode) & 0o000:'
breaks 'the token goes to another machine in clear' $P \
  'if parts.scheme == "http" and parts.hostname not in' \
  'if False and parts.hostname not in'
breaks "a member's token is taken" $P \
  '.get("role") != "admin":' \
  '.get("role") is None:'
breaks 'the gateway is restarted without a word' $P \
  'if self.options.restart:' \
  'if True:'
breaks 'nobody waits for the gateway' $P \
  'came = self.back(ready)' \
  'came = True'
breaks "the Agent's file is not put back" $P \
  '            self.write_toml(before)' \
  '            self.write_toml(text)'
breaks 'the gateway is not started again with its old file' $P \
  'docker("restart", self.gateway["Id"], may_fail=True)' \
  'pass'
breaks 'the network and the door stay after a failure' $P \
  'for step in reversed(self.undo):' \
  'for step in []:'
breaks "the Agent's own check is not asked" $P \
  'if problem and not fault:' \
  'if False:'
breaks 'the file is changed without a copy' $P \
  '            file.write(before)' \
  '            file.write("")'
breaks 'the network is open to the outside' $P \
  'docker("network", "create", "--internal", "--subnet"' \
  'docker("network", "create", "--subnet"'
breaks "a range of the machine's routes is taken" $P \
  'used.append(ipaddress.ip_network(word, strict=False))' \
  'ipaddress.ip_network(word, strict=False)'
breaks "a range of Docker's is taken" $P \
  'used.append(ipaddress.ip_network(config["Subnet"], strict=False))' \
  'ipaddress.ip_network(config["Subnet"], strict=False)'
breaks 'a second run writes the profile again' $P \
  'elif self.prof.get("instructions") != self.skill() or' \
  'elif True or'
breaks 'a change by hand is overwritten' $P \
  'hand = lambda said: "by hand" in said and not overwrite' \
  'hand = lambda said: False'
breaks 'what an administrator chose in the profile is lost' $P \
  'if k not in ("id", "shared", "updated_at", "usable", "unusable_field")}' \
  'if k in ("name", "display_name", "version")}'
breaks "somebody else's connector is taken for ours" $P \
  'if self.named_elsewhere() or (self.conn and not ours):' \
  'if False:'
breaks 'a check puts things right' $P \
  '        if options.check:' \
  '        if False:'
breaks "a removal takes the block first, and the Agent forgets nothing" $P \
  '        live = self.live()' \
  '        live = None'
breaks 'the skill comes with its front matter' $P \
  'text, count=1, flags=re.S).strip()' \
  'text, count=1).strip()'
breaks 'an older Agent is not told from a fault' $P \
  'if status in (404, 405) and method == "GET":' \
  'if False:'
breaks 'an install goes and leaves the Agent with a connector that leads nowhere' $I \
  '[ $leave = yes ] || [ ! -f "$folder/agent-plugin.json" ] ||' \
  '[ $leave = yes ] || true ||'
breaks 'nobody can remove a Ledger whose Agent is gone' $I \
  '    --leave-the-agent) leave=yes; shift ;;' \
  '    --leave-the-agent) leave=no; shift ;;'
breaks 'a Ledger that is gone keeps its connector in the Agent' $P \
  'if options.remove and os.path.isdir(plugin.folder):' \
  'if False:'
breaks 'the old door goes before the new one opens' $P \
  'docker("rename", self.door, self.old_door)' \
  'docker("rm", "-f", self.door)'
breaks 'the old door comes back with the new one'"'"'s file' $P \
  'if before is not None:' \
  'if False:'
breaks 'a time limit of their own is a broken way' $P \
  'return 1 if any(self.parts_them(*one) for one in found) else 3' \
  'return 1'
breaks 'a broken way is a change by hand' $P \
  'return 1 if any(self.parts_them(*one) for one in found) else 3' \
  'return 3'
breaks 'a connector that is switched off counts as a way' $P \
  'or not entry.get("enabled")' \
  'or False'
breaks 'a check that knows nothing says that the way is broken' $P \
  'return 2 if cannot_tell else problem.code' \
  'return problem.code'
breaks 'who looks waits for who sets up' $P \
  'if not options.check:' \
  'if True:'
if scripts/tests/agent_plugin_test.py >/dev/null 2>&1; then echo "restored: the tests pass again on the program as it is"; else echo "NOT RESTORED: the tests fail on the program as it is"; exit 3; fi
echo "breaks: $caught caught, $missed missed or not run"
[ "$missed" = 0 ] && exit 1 || exit 2
