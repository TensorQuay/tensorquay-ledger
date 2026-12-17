# The founder's hand check at the end of M4

`m4-gate-tql.md`, section 1: "a preview and a stale token; a held journal, approved; an agent refused at approval;
`tql describe`; a file of commands." Each is a promise of M4 that you can see for yourself in a few lines:

| | The promise | What you will see |
|---|---|---|
| 1 | A commit is refused if what its preview read has changed | Your preview's token, used after the manager sold a pair: refused, exit 6, naming what changed. Without the token, judged on the stock as it is |
| 2 | A rule can hold a command for approval, and the approval commits on the state as it is then | The manager's sale of three pairs is held, exit 3, and moves nothing; you approve it, and the event names the manager and you |
| 3 | An agent never decides | The manager's agent, even given the permission, is refused (exit 5); you reject the request with a reason |
| 4 | `tql` can ask the service what a command needs | `tql describe journal post`: who may run it, its inputs, the rule that now applies, an example, its error codes |
| 5 | A file of commands is one report, and safe to apply twice | Four lines, one refused: exit 2; applied again, the done lines replay and nothing is written twice |

Everything runs on this machine only, with the development database (`scripts/dev-db`), and takes about fifteen
minutes. It was rehearsed exactly as written on 1 December 2026 (`HAND-CHECK-rehearsal.sh` runs the same lines in
one go and checks that every command line of section 2 is among them; its run is
`evidence/HAND-CHECK-rehearsal.green.log`). The answers shown are from that run; ids, times and sequence numbers may
differ.

**About credentials.** Each one is shown once, when it is issued, and kept nowhere in the clear. The sheet puts the
owner's in a file only you can read, and the others in shell variables (`$MGR`, `$AGENT`), so none of them is ever
on the screen. `LEDGER_CREDENTIAL=$MGR tql ...` runs one command as the manager.

## 1. Ready

```
cd tensorquay-ledger
. .dev/local.env && scripts/dev-db up
scripts/capped cargo build
set -a; . .dev/db.env; set +a          # the database settings, into this shell only; nothing is printed
docker exec ledger-dev-db psql -U postgres -qc "create database ledger owner ledger_owner"
target/debug/ledgerd migrate
target/debug/ledgerd init --business "Bugis Shoes" --time-zone Asia/Singapore --credential-file .dev/owner.credential
```

`migrate` says `applied 22 migrations (...); the database is at version 22`. `init` says
`created the business Bugis Shoes (time zone Asia/Singapore) and its owner` and
`the owner's credential is in .dev/owner.credential, readable by its owner only`.

Start the service in a second terminal (with the same first two lines and the `set -a` line), and leave it running:

```
LEDGER_LISTEN=127.0.0.1:7460 target/debug/ledgerd serve        # says: listening on 127.0.0.1:7460
```

Back in the first terminal, you are the owner:

```
export LEDGER_URL=http://127.0.0.1:7460 LEDGER_CREDENTIAL_FILE=.dev/owner.credential
alias tql=target/debug/tql
```

## 2. The shop, then the five things to try

The shop: ten black shoes at Bugis, a manager, and the manager's back-office agent. The agent's role is even given
the permission to decide, to show that an agent still never does. One rule of the business: a manager's journal of
more than two pairs needs approval. Paste the block; each line answers `{"ok":true}`.

```
tql account add --code LOC-BUGIS --name "Bugis floor" --kind quantity --key s1 | jq -c '{ok}'
tql account add --code BND-SUPPLIERS --name Suppliers --kind boundary --key s2 | jq -c '{ok}'
tql account add --code BND-CUSTOMERS --name Customers --kind boundary --key s3 | jq -c '{ok}'
tql item add --code SHOE --name "Black shoe" --variant sku=SHOE-38-BLK --key s4 | jq -c '{ok}'
tql journal post --kind quantity --key s5 --line account=LOC-BUGIS,sku=SHOE-38-BLK,quantity=10 --line account=BND-SUPPLIERS,sku=SHOE-38-BLK,quantity=-10 | jq -c '{ok}'
tql actor add --code mgr --kind person --key s6 | jq -c '{ok}'
tql actor add --code agent-b --kind agent --for mgr --key s7 | jq -c '{ok}'
tql role grant --actor mgr --role manager --units ROOT --key s8 | jq -c '{ok}'
tql role grant --actor agent-b --role back-office-agent --units ROOT --key s9 | jq -c '{ok}'
tql permission set --role back-office-agent --resource group:approval --scope unit --key s10 | jq -c '{ok}'
tql rule set --code sale.big --applies-to group:journal --effect approval --fact quantity --over 2 --roles manager --key s11 | jq -c '{ok}'
MGR=$(tql credential issue --actor mgr --key c1 | jq -r .result.credential)
AGENT=$(tql credential issue --actor agent-b --key c2 | jq -r .result.credential)
```

The keys (`--key s1` and so on) make a pasted line safe to paste again: the second time it replays the first answer
and writes nothing.

`echo "exit ${PIPESTATUS[0]}"` after a line prints the exit code of `tql` itself, not of `jq`. `echo "exit $?"` does
the same after a line without `jq`. 0 done, 2 refused by a rule, 3 held for approval, 5 not permitted, 6 a conflict.

**1. A preview, then a commit on a state that has changed.** You preview a sale of two pairs and keep its token. The
manager then sells one pair from the same shelf. Your commit with the token is refused; without it, your sale is judged
on the stock as it is:

```
TOKEN=$(tql journal post --kind quantity --dry-run --line account=LOC-BUGIS,sku=SHOE-38-BLK,quantity=-2 --line account=BND-CUSTOMERS,sku=SHOE-38-BLK,quantity=2 | jq -r .state_token)
LEDGER_CREDENTIAL=$MGR tql journal post --kind quantity --key mgr-1 --line account=LOC-BUGIS,sku=SHOE-38-BLK,quantity=-1 --line account=BND-CUSTOMERS,sku=SHOE-38-BLK,quantity=1 | jq -c '{ok}'
tql journal post --kind quantity --key own-1 --state-token "$TOKEN" --line account=LOC-BUGIS,sku=SHOE-38-BLK,quantity=-2 --line account=BND-CUSTOMERS,sku=SHOE-38-BLK,quantity=2 | jq -c '{ok, rule: .error.rule.id, message: .error.message}'; echo "exit ${PIPESTATUS[0]}"
tql journal post --kind quantity --key own-2 --line account=LOC-BUGIS,sku=SHOE-38-BLK,quantity=-2 --line account=BND-CUSTOMERS,sku=SHOE-38-BLK,quantity=2 | jq -c '{ok}'; echo "exit ${PIPESTATUS[0]}"
```

```text
{"ok":true}
{"ok":false,"rule":"gate.state-changed","message":"what the preview read has changed since: balance BND-CUSTOMERS SHOE-38-BLK, balance LOC-BUGIS SHOE-38-BLK"}
exit 6
{"ok":true}
exit 0
```

**2. A held journal, approved.** The manager sells three pairs: the rule holds it, and the stock does not move. You
approve it; it commits on the stock as it is now, and its event names both of you:

```
LEDGER_CREDENTIAL=$MGR tql journal post --kind quantity --key mgr-2 --line account=LOC-BUGIS,sku=SHOE-38-BLK,quantity=-3 --line account=BND-CUSTOMERS,sku=SHOE-38-BLK,quantity=3 --output table; echo "exit $?"
tql balance list --account LOC-BUGIS --output table
tql approval approve --request APR-000001 --key ok-1 --output table; echo "exit $?"
tql balance list --account LOC-BUGIS --output table
docker exec ledger-dev-db psql -U postgres -d ledger -c "select e.seq, e.command, a.code as actor, x.code as approved_by from kernel.event e join foundation.actor a on a.business_id = e.business_id and a.id = e.actor_id left join foundation.actor x on x.business_id = e.business_id and x.id = e.approved_by order by e.seq desc limit 1"
```

```text
held: APR-000001, approvers owner: sale.big: a journal command over a quantity of 2 by a manager needs approval
exit 3
account    available  pending_out  quantity  sku
LOC-BUGIS  7.0000     0.0000       7.0000    SHOE-38-BLK
done: approval.approve
exit 0
account    available  pending_out  quantity  sku
LOC-BUGIS  4.0000     0.0000       4.0000    SHOE-38-BLK
 seq |   command    | actor | approved_by
-----+--------------+-------+-------------
  18 | journal.post | mgr   | owner
```

Seven before (ten, less the manager's one and your two), four after. The journal is the manager's, approved by you.

**3. An agent never decides.** The manager sells three more; the agent tries to approve it and is refused, though its
role was given the permission to decide. You reject it, with a reason:

```
LEDGER_CREDENTIAL=$MGR tql journal post --kind quantity --key mgr-3 --line account=LOC-BUGIS,sku=SHOE-38-BLK,quantity=-3 --line account=BND-CUSTOMERS,sku=SHOE-38-BLK,quantity=3 | jq -c '{request: .error.facts.request}'
LEDGER_CREDENTIAL=$AGENT tql approval approve --request APR-000002 --key agent-1 --output table; echo "exit $?"
tql approval reject --request APR-000002 --reason "Not before the stock count" --key no-1 | jq -c '{ok}'
tql approval get --request APR-000002 --output table
```

```text
{"request":"APR-000002"}
forbidden: access.not-permitted: agent-b may not decide APR-000002: a person decides
exit 5
{"ok":true}
approvers: owner
command: journal.post
decided_at: 2026-11-30T20:07:13.191992+00:00
decided_by: owner
expires_at: 2026-12-07T20:07:13.168116+00:00
inputs: {"kind":"quantity","lines":[{"account":"LOC-BUGIS","quantity":"-3","sku":"SHOE-38-BLK"},{"account":"BND-CUSTOMERS","quantity":"3","sku":"SHOE-38-BLK"}]}
on_behalf_of: none
proposed_by: mgr
reason: Not before the stock count
request: APR-000002
rule: sale.big
status: rejected
```

A request not decided in seven days expires on its own (`expires_at`); the times are in UTC.

**4. Ask the service what a command needs.** What an agent, or a person, reads before using a command, and the
state of the service:

```
tql describe journal post --output table
tql status --output table
```

```text
journal.post (command): Post an entry that balances for each item and in each currency
permission: command:journal.post, group:journal or group:*
inputs:
  flag            kind               what
  --pending       flag               A hold: what it takes is reserved, nothing is posted
  --expires-at    time               For a hold: when the job worker voids it
  --kind          choice   required  What the entry moves (quantity, money)
  --effective-at  time               When it takes effect
  --line          records  required  The lines, at least two
  --unit          code               The document's unit; when not given, the nearest unit holding every location it touches
rules:
  sale.big: a journal command over a quantity of 2 by a manager needs approval
example: tql journal post --kind quantity --line account=<code>
errors: ok 0, error 1, refused 2, needs_approval 3, invalid 4, forbidden 5, conflict 6
registry: m4.7
last_backup: none
last_event: {"command":"approval.reject","recorded_at":"2026-11-30 20:07:13.192483+00","seq":20}
last_verification: none
registry_version: m4.7
schema_version: 22
```

The rule you set in the shop is listed in words. `tql commands` lists every command and read the same way.

**5. A file of commands, one report.** A morning at Bugis as a file: a sale, a delivery, a sale of more than there
is, and the stock. Write it, apply it, then apply it again; then once more, stopping at the first failure:

```
cat > .dev/day.tql <<'EOF'
# A morning at Bugis: a sale, a delivery, a sale of more than there is, and the stock.
journal post --kind quantity --line account=LOC-BUGIS,sku=SHOE-38-BLK,quantity=-1 --line account=BND-CUSTOMERS,sku=SHOE-38-BLK,quantity=1
journal post --kind quantity --line account=LOC-BUGIS,sku=SHOE-38-BLK,quantity=4 --line account=BND-SUPPLIERS,sku=SHOE-38-BLK,quantity=-4
journal post --kind quantity --line account=LOC-BUGIS,sku=SHOE-38-BLK,quantity=-50 --line account=BND-CUSTOMERS,sku=SHOE-38-BLK,quantity=50
balance list --account LOC-BUGIS
EOF
tql apply -f .dev/day.tql --output table; echo "exit $?"
tql apply -f .dev/day.tql --output table; echo "exit $?"
tql apply -f .dev/day.tql --stop-on-error --output table; echo "exit $?"
```

```text
line  outcome  words                                                         message
2     done     journal post --kind quantity --line account=LOC-BUGIS,sku=S…
3     done     journal post --kind quantity --line account=LOC-BUGIS,sku=S…
4     refused  journal post --kind quantity --line account=LOC-BUGIS,sku=S…  account.no-negative: LOC-BUGIS has 7.0000 of SHOE-38-BLK available; the entry takes 50.0000
5     done     balance list --account LOC-BUGIS
counts: done 3, refused 1
exit 2
line  outcome   words                                                         message
2     replayed  journal post --kind quantity --line account=LOC-BUGIS,sku=S…
3     replayed  journal post --kind quantity --line account=LOC-BUGIS,sku=S…
4     refused   journal post --kind quantity --line account=LOC-BUGIS,sku=S…  account.no-negative: LOC-BUGIS has 7.0000 of SHOE-38-BLK available; the entry takes 50.0000
5     done      balance list --account LOC-BUGIS
counts: done 1, replayed 2, refused 1
exit 2
line  outcome   words                                                         message
2     replayed  journal post --kind quantity --line account=LOC-BUGIS,sku=S…
3     replayed  journal post --kind quantity --line account=LOC-BUGIS,sku=S…
4     refused   journal post --kind quantity --line account=LOC-BUGIS,sku=S…  account.no-negative: LOC-BUGIS has 7.0000 of SHOE-38-BLK available; the entry takes 50.0000
stopped at line 4 (--stop-on-error)
counts: replayed 2, refused 1
exit 2
```

The exit code is the worst outcome of the file: 2, a refusal. Each line without its own key gets one from the file's
digest and its line number, so the second run replays the two journals and writes nothing new. The refused line is
tried again and refused again. A changed file would be new keys. `--output json` gives the same report as one
envelope for a program, with each line's words, key, exit code and full answer.

## 3. Tidy up

Stop the service with Ctrl+C (it says `ledgerd: stopped`), then:

```
docker exec ledger-dev-db psql -U postgres -qc "drop database ledger with (force)"
rm .dev/owner.credential .dev/day.tql
```

## If something differs

Tell me the check's number and what came back. The first rehearsal of this sheet found a fault before you saw it.
Three of `tql`'s tables were wrong against the real service's answers:
- check 2's approval showed a table of balances instead of `done`;
- check 3's request showed blank lines;
- check 4's `describe` showed only the error codes.

The answers themselves and every exit code were right. The tables are fixed and tested (`fix-tql-tables.md`, #49),
and the second rehearsal is the one shown here.
