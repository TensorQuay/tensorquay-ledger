# The founder's hand check at the end of M5

`m5-dictionary-rules-calculations.md`, section 1: "add a custom field and see it checked; a rule shown back in words; a
rule that changes on a date; a leave entitlement explained, then adjusted after a promotion." Each is a promise of M5
that you can see for yourself in a few lines:

| | The promise | What you will see |
|---|---|---|
| 1 | Your own fields are part of every command at once | `season` added; `tql describe item add` lists `--season` at once; a value outside its choices is refused (exit 4); none takes the default |
| 2 | A rule can be checked and said in words before you save it | `tql rule check` gives the rule in plain words, and what would satisfy it |
| 3 | A rule can change on a date | The same journal of 400.00: recorded on 30 November, held for approval on 1 December (exit 3, naming the December rule) |
| 4 | A computed value says where it came from, and follows its inputs | P-MEI's 2027 leave: 15.0 days, explained (the formula in words, version 1, her grade and join day); a promotion from 1 July; the recheck credits the difference, 1.0, naming the promotion; a second recheck changes nothing |

Everything runs on this machine only, with the development database (`scripts/dev-db`), and takes about fifteen
minutes. It was rehearsed exactly as written on 5 December 2026 (`HAND-CHECK-rehearsal.sh` runs the same lines in
one go and checks that every command line of section 2 is among them; its run is
`evidence/HAND-CHECK-rehearsal.green.log`). The answers shown are from that run; ids and times may differ.

**About credentials.** The owner's credential is shown once, by `init`, into a file only you can read
(`.dev/owner.credential`), and never on the screen.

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

Start the service in a second terminal (with the same first two lines and the `set -a` line), and leave it running:

```
LEDGER_LISTEN=127.0.0.1:7460 target/debug/ledgerd serve
```

## 2. The four checks

In the first terminal:

```
export LEDGER_URL=http://127.0.0.1:7460 LEDGER_CREDENTIAL_FILE=.dev/owner.credential
alias tql=target/debug/tql
```

### 1. A field of your own, checked

```
tql field add --record-type item --name season --data-type choice --allowed-values SS26,AW26 --default SS26 --key f1 | jq -c '{ok}'
tql describe item add | jq -c '[.result.inputs[].name]'
tql item add --code BAG --name "Tote bag" --variant sku=BAG-1 --season XX99 --key i1 | jq -c '{ok, message: .error.message}'; echo "exit ${PIPESTATUS[0]}"
tql item add --code BAG --name "Tote bag" --variant sku=BAG-1 --key i2 | jq -c '{ok}'
tql record get --type item --code BAG | jq -c '.result.record.fields'
```

```text
{"ok":true}
["code","name","kind","variants","unit","effective_at","season"]
{"ok":false,"message":"season: \"XX99\" is not one of SS26, AW26"}
exit 4
{"ok":true}
{"season":"SS26"}
```

The field is an input of `item add` the moment it exists. `XX99` is refused, naming the field and its choices (exit 4); a bag added without a season takes `SS26`, the default.

### 2. A rule, said back in words

```
tql rule check --applies-to group:journal --currency SGD --condition "amount > 300.00 && lines.count() <= 20" | jq -c '.result | {words, satisfy}'
```

```text
{"words":"the amount is over SGD 300.00 and the number of lines is at most 20","satisfy":"the amount would have to be at most SGD 300.00, or the number of lines would have to be over 20"}
```

Nothing is saved: the rule is said back in plain words, with what would satisfy it.

### 3. A rule that changes on a date

```
tql account add --code CASH --name Cash --kind money --currency SGD --allow-negative true --key a1 | jq -c '{ok}'
tql account add --code SALES --name Sales --kind money --currency SGD --allow-negative true --key a2 | jq -c '{ok}'
tql rule set --code journal.limit.nov --applies-to group:journal --effect approval --condition "amount > 500.00" --currency SGD --valid-to 2026-11-30 --key r1 | jq -c '{ok}'
tql rule set --code journal.limit.dec --applies-to group:journal --effect approval --condition "amount > 300.00" --currency SGD --valid-from 2026-12-01 --key r2 | jq -c '{ok}'
tql journal post --kind money --effective-at 2026-11-30T12:00:00+08:00 --line account=CASH,currency=SGD,amount_minor=40000 --line account=SALES,currency=SGD,amount_minor=-40000 --key j1 | jq -c '{ok}'; echo "exit ${PIPESTATUS[0]}"
tql journal post --kind money --effective-at 2026-12-01T12:00:00+08:00 --line account=CASH,currency=SGD,amount_minor=40000 --line account=SALES,currency=SGD,amount_minor=-40000 --key j2 | jq -c '{ok, rule: .error.rule.id, message: .error.message}'; echo "exit ${PIPESTATUS[0]}"
```

```text
{"ok":true}
{"ok":true}
{"ok":true}
{"ok":true}
{"ok":true}
exit 0
{"ok":false,"rule":"journal.limit.dec","message":"journal.limit.dec: the amount is over SGD 300.00, so it needs approval"}
exit 3
```

The same 400.00 sale: recorded on 30 November, under that month's limit of 500.00; held for approval on 1 December (exit 3), naming the December rule and why.

### 4. A leave entitlement, explained, then adjusted after a promotion

```
tql account add --code LEAVE-ANNUAL --name "Annual leave" --kind quantity --key l1 | jq -c '{ok}'
tql account add --code BND-ENTITLEMENT --name Entitlement --kind boundary --key l2 | jq -c '{ok}'
tql item add --code LEAVE --name Leave --kind day --variant sku=LEAVE-DAY --key l3 | jq -c '{ok}'
tql field add --record-type party --name grade --data-type choice --allowed-values G1,G2,G3 --key l4 | jq -c '{ok}'
tql field add --record-type party --name joined --data-type date --time-kind fact --key l5 | jq -c '{ok}'
tql party add --code P-MEI --kind person --name "Mei Lin" --roles employee --grade G2 --joined 2025-03-15 --effective-at 2026-01-01T00:00:00+08:00 --key l6 | jq -c '{ok}'
tql ratetable define --code leave_days --name "Days of annual leave by grade" --keys grade:text --values days:number --key l7 | jq -c '{ok}'
tql raterow set --table leave_days --keys grade:G2 --values days:14 --valid-from 2026-01-01 --key l8 | jq -c '{ok}'
tql raterow set --table leave_days --keys grade:G3 --values days:16 --valid-from 2026-01-01 --key l9 | jq -c '{ok}'
tql calculation define --code leave_entitlement --formula "min(lookup(leave_days, record.grade).days + years_between(record.joined, period.start), 18)" --record-type party --fields grade,joined --tables leave_days --period year --output-scale 1 --on-input-change adjust --valid-from 2026-01-01 --key l10 | jq -c '{ok}'
tql calculation post --calculation leave_entitlement --for P-MEI --as-of 2027-01-01 --to LEAVE-ANNUAL --from BND-ENTITLEMENT --sku LEAVE-DAY --key l11 | jq -c '.result | {value}'
tql explain --account LEAVE-ANNUAL --party P-MEI --sku LEAVE-DAY | jq -c '.result.chain[] | {value, version, words, read: .inputs.parts[0].record}'
tql party update --code P-MEI --grade G3 --effective-at 2027-07-01T00:00:00+08:00 --key l12 | jq -c '{ok}'
tql calculation recheck --dry-run | jq -c '.result.values[] | {posted, now, difference, done}'
tql calculation recheck --key l13 | jq -c '.result.values[] | {posted, now, difference, done}'
tql explain --account LEAVE-ANNUAL --party P-MEI --sku LEAVE-DAY | jq -c '.result | {total, chain: [.chain[] | {value, cause: .cause.command}]}'
tql calculation recheck --key l14 | jq -c '.result.values[] | {difference, done}'
```

```text
{"ok":true}
{"ok":true}
{"ok":true}
{"ok":true}
{"ok":true}
{"ok":true}
{"ok":true}
{"ok":true}
{"ok":true}
{"ok":true}
{"value":"15.0"}
{"value":"15.0","version":1,"words":"the smaller of the days of the row of the leave days for the grade of the record plus the full years from the joined of the record to the start of the period and 18","read":{"grade":"G2","joined":"2025-03-15"}}
{"ok":true}
{"posted":"15.0","now":"16.0","difference":"1.0","done":"adjusted"}
{"posted":"15.0","now":"16.0","difference":"1.0","done":"adjusted"}
{"total":"16.0","chain":[{"value":"15.0","cause":null},{"value":"1.0","cause":"party.update"}]}
{"difference":"0.0","done":"unchanged"}
```

Mei's 2027 leave is 15.0 days: 14 for her grade, plus one full year. `explain` shows the formula in words, the version that made it, and what it read (G2, joined 15 March 2025). After the promotion from 1 July, the dry run shows the difference and writes nothing. The recheck credits it: January to June at 15 and July to December at 17, weighed by days, is 16.0. `explain` now shows the chain, the adjustment naming the promotion. A second recheck changes nothing. (The job also rechecks by itself within 15 seconds of the promotion. If it gets there first, your recheck says `unchanged`, and `explain` shows the job's adjustment.)

## 3. Tidy up

Stop the service (Ctrl-C in its terminal), then:

```
docker exec ledger-dev-db psql -U postgres -qc "drop database ledger with (force)"
rm -f .dev/owner.credential
```
