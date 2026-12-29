//! Asked twice (milestone M8): what is like a request that waits. A second command under another key is a second command, and
//! right so: two customers buy the same shoe. But whoever says yes to the second must not be the last to hear of the first.
//!
//! It is told and never refused: on the approval page, in `approval.get` and `approval.list`, and in the answer to a command that
//! is held. What is named is what the reader finds with `approval.get` and `document.get` anyway, and nothing hints at the rest.
use super::*;
use ledger_api::{InputKind, InputSpec};
use sqlx::Row;
use std::collections::{BTreeMap, BTreeSet};

/// So many are named; of the others their number.
const NAMED: usize = 3;

/// From so many booked on, one line stands for all of them: a counter with ten products sells the same all day.
const MANY: usize = 10;

/// In the form of a page that was shown again for this: its next press decides, whatever came since. Else a busy shop never gets a yes through.
pub const READ_AGAIN: &str = "*";

/// What the page didn't show when its button was pressed.
pub const LIKE_ONE_SINCE: &str = "approval.like-one-since";

/// Free words: an agent writes them otherwise the second time. A choice of the same name (why goods went) is none.
const FREE_WORDS: [&str; 7] = [
    "note",
    "notes",
    "reason",
    "description",
    "words",
    "label",
    "title",
];

/// Whether an input says nothing about what is asked: the day (it is compared by itself), how it is paid, and free words.
fn says_nothing(name: &str, kind: InputKind) -> bool {
    rules::DAYS.contains(&name)
        || name == "method"
        || (FREE_WORDS.contains(&name) && kind != InputKind::Choice)
}

/// A value as it is compared: small and large letters are one, 5.00 is 5, a list has no order, and what isn't given isn't there.
fn plain(value: &Value) -> Value {
    match value {
        Value::String(text) => {
            let text = text.trim().to_uppercase();
            let short = match text.split_once('.') {
                Some((_, places))
                    if is_decimal(&text) && places.bytes().all(|b| b.is_ascii_digit()) =>
                {
                    text.trim_end_matches('0').trim_end_matches('.').to_string()
                }
                _ => text,
            };
            Value::String(short)
        }
        Value::Number(number) => Value::String(number.to_string()),
        Value::Array(items) => {
            let mut each: Vec<Value> = items.iter().map(plain).collect();
            each.sort_by_key(Value::to_string);
            Value::Array(each)
        }
        Value::Object(fields) => Value::Object(
            fields
                .iter()
                .filter(|(name, value)| !says_nothing(name, InputKind::Text) && is_given(value))
                .map(|(name, value)| (name.clone(), plain(value)))
                .collect(),
        ),
        other => other.clone(),
    }
}

fn is_given(value: &Value) -> bool {
    !matches!(value, Value::Null | Value::Bool(false))
}

/// The goods a command moves, by the list they stand in and their code, in ten-thousandths of a piece. None where it has no such
/// lines: an entry's lines name accounts.
fn goods_of(inputs: &Value) -> Option<BTreeMap<(&'static str, String), i128>> {
    let mut goods = BTreeMap::new();
    for list in ["lines", "returns"] {
        for line in inputs[list].as_array().into_iter().flatten() {
            if !line["account"].is_null() {
                return None;
            }
            let sku = line["sku"].as_str()?.trim().to_uppercase();
            let quantity = line["quantity"].as_str().or(line["counted"].as_str())?;
            let (sign, size) = match quantity.strip_prefix('-') {
                Some(size) => (-1, size),
                None => (1, quantity),
            };
            *goods.entry((list, sku)).or_insert(0) += sign * said::pieces(&json!(size))?;
        }
    }
    (!goods.is_empty()).then_some(goods)
}

/// Whether two commands of one name ask the same, but for their day and their sum, which are compared where they are read.
///
/// With goods: as many of the same, whatever the prices, the discounts and the way it is paid. Without: the same inputs. In both,
/// what names something (a customer, an order, a paper, a place) must not contradict: two bank references are two payments, while
/// one that is named and one that isn't are like.
pub(crate) fn alike(specs: &[InputSpec], mine: &Value, theirs: &Value) -> bool {
    let none = |inputs: &Value| inputs["lines"].is_null() && inputs["returns"].is_null();
    let goods = match (goods_of(mine), goods_of(theirs)) {
        (Some(one), Some(other)) if one != other => return false,
        (Some(_), Some(_)) => true,
        // all that is left of a paper: once by its lines, once by its number alone
        (Some(_), None) => none(theirs) && !mine["of"].is_null() && !theirs["of"].is_null(),
        (None, Some(_)) => none(mine) && !mine["of"].is_null() && !theirs["of"].is_null(),
        (None, None) => false,
    };
    let names: BTreeSet<&String> = [mine, theirs]
        .iter()
        .filter_map(|inputs| inputs.as_object())
        .flat_map(Map::keys)
        .collect();
    names.into_iter().all(|name| {
        let kind = specs
            .iter()
            .find(|spec| spec.name == *name)
            .map_or(InputKind::Text, |spec| spec.kind);
        let names_something = matches!(kind, InputKind::Text | InputKind::Code | InputKind::Choice);
        if says_nothing(name, kind) || (goods && (!names_something || name.ends_with("tax_code"))) {
            return true;
        }
        let (one, other) = (&mine[name.as_str()], &theirs[name.as_str()]);
        match (is_given(one), is_given(other)) {
            (true, true) => plain(one) == plain(other),
            (false, false) => true,
            _ => names_something || matches!(kind, InputKind::Time | InputKind::Date),
        }
    })
}

/// Something like a request that waits.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Like {
    request: Option<String>,
    document: Option<String>,
    /// `pending`, `committed`, `rejected`; `recorded` where nobody was asked.
    status: String,
    by: String,
    at: String,
    /// By the shop's clock: `today at 14:02`, `on 27 December 2026 at 14:02`.
    when: String,
    /// Rejected before, under the same reference: its command.
    again: Option<String>,
}

impl Like {
    /// Its number, as the page's form carries it.
    fn number(&self) -> &str {
        self.request
            .as_deref()
            .or(self.document.as_deref())
            .unwrap_or_default()
    }

    /// Whether it is in the books, so that a yes would book the same again.
    fn booked(&self) -> bool {
        matches!(self.status.as_str(), "committed" | "recorded")
    }

    /// One sentence without its stop. It never says a sum.
    fn words(&self) -> String {
        let (number, by, when) = (self.number(), &self.by, &self.when);
        if let Some(command) = &self.again {
            let what = if command == "sale.record" {
                "This order"
            } else {
                "The same reference"
            };
            return format!("{what} was rejected by {by} {when} ({number})");
        }
        match (self.status.as_str(), &self.document) {
            ("committed", Some(paper)) => {
                format!("Like {number}, approved by {by} {when} ({paper})")
            }
            ("committed", None) => format!("Like {number}, approved by {by} {when}"),
            ("pending", _) => format!("Like {number}, asked by {by} {when}: it waits too"),
            ("rejected", _) => format!("Like {number}, rejected by {by} {when}"),
            _ => format!("Like {number}, recorded by {by} {when}"),
        }
    }

    /// One sentence for all that are booked, this one the newest of them.
    fn words_for(&self, times: usize) -> String {
        let last = self.document.as_deref().unwrap_or(self.number());
        format!(
            "Like it {times} times the same day, last {last} {}",
            self.when
        )
    }

    fn told(&self) -> Value {
        let mut told =
            json!({"status": self.status, "by": self.by, "at": self.at, "words": self.words()});
        for (name, number) in [("request", &self.request), ("document", &self.document)] {
            if let Some(number) = number {
                told[name] = json!(number);
            }
        }
        told
    }
}

/// Each as it is told. The booked ones come first, the newest on top: where they are many it stands for all, with their number in `times`.
fn told(found: &[Like]) -> Vec<Value> {
    let mut told: Vec<Value> = found.iter().map(Like::told).collect();
    let times = found.iter().filter(|one| one.booked()).count();
    if times >= MANY {
        told.drain(1..times);
        told[0]["words"] = json!(found[0].words_for(times));
        told[0]["times"] = json!(times);
    }
    told
}

/// What an answer says of them: `like`, and in `like_more` how many more there are. Nothing where nothing is like.
pub(crate) fn tell(found: &[Like], answer: &mut Value) {
    let mut told = told(found);
    if told.is_empty() {
        return;
    }
    if told.len() > NAMED {
        answer["like_more"] = json!(told.len() - NAMED);
        told.truncate(NAMED);
    }
    answer["like"] = json!(told);
}

/// What the page's form carries: the numbers of those that are booked, all of them.
pub(crate) fn booked(found: &[Like]) -> Vec<&str> {
    let booked = found.iter().filter(|one| one.booked());
    booked.map(Like::number).collect()
}

/// The answer to a held command, with what is like it and the way back: whoever asked twice by mistake can still end it.
pub(crate) fn with_like_ones(mut held: ErrorBody, found: &[Like], number: &str) -> ErrorBody {
    if found.is_empty() {
        return held;
    }
    let mut told = json!({});
    tell(found, &mut told);
    let back = format!("tql approval reject --request {number}");
    let named = told["like"].as_array().map_or(0, Vec::len);
    let more = match named + told["like_more"].as_u64().map_or(0, |more| more as usize) {
        1 => String::new(),
        n => format!(" And {} more.", n - 1),
    };
    held.message = format!(
        "{}. {}.{more} If this is the same again, take it back: {back}",
        held.message,
        told["like"][0]["words"].as_str().unwrap_or_default()
    );
    for name in ["like", "like_more"] {
        if !told[name].is_null() {
            held = held.with_fact(name, told[name].clone());
        }
    }
    held.with_fact("take_back", back)
}

/// The request that is asked about: what it asks, for what sum where that counts, where, and on which day.
struct Mine<'a> {
    number: &'a str,
    command: &'a str,
    specs: &'a [InputSpec],
    inputs: &'a Value,
    units: &'a [String],
    sum: Option<i64>,
    dated: bool,
    day: Option<&'a str>,
}

impl Mine<'_> {
    fn asks_as(&self, theirs: &Value) -> bool {
        alike(self.specs, self.inputs, theirs)
    }
}

/// Somebody who reads, with what they hold: read before a lock is taken, as a second connection asked for inside could starve the pool.
pub(crate) struct Reader {
    principal: Principal,
    holdings: Arc<ledger_control::Holdings>,
    now: i64,
}

/// A press on the approval page: who pressed, and what their page named as booked.
pub(crate) struct Pressed {
    pub(crate) reader: Reader,
    pub(crate) shown: Vec<String>,
}

/// The day something stands on, by the shop's clock (`p` the request, `b` the business, $3 whether the command takes a day): the one
/// it names; else the day it was asked; and for a command that takes none, the day it was decided.
const ITS_DAY: &str = "(select case \
       when pg_input_is_valid(n.at, case when length(n.at) = 10 then 'date' else 'timestamptz' end) then \
         case when length(n.at) = 10 then n.at::date else (n.at::timestamptz at time zone b.time_zone)::date end \
       when $3 then (p.created_at at time zone b.time_zone)::date \
       else (coalesce(p.decided_at, clock_timestamp()) at time zone b.time_zone)::date end \
     from (select coalesce(p.inputs ->> 'effective_at', p.inputs ->> 'as_of', p.inputs ->> 'paid_on') as at) n)";

/// A moment as programs read it, and as a person says it.
fn moment(at: &str) -> String {
    format!(
        "to_char({at} at time zone 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"'), \
         case when ({at} at time zone b.time_zone)::date = (clock_timestamp() at time zone b.time_zone)::date \
              then 'today' else 'on ' || to_char({at} at time zone b.time_zone, 'FMDD FMMonth YYYY') end \
           || to_char({at} at time zone b.time_zone, '\" at \"HH24:MI')"
    )
}

impl Gate {
    pub(crate) async fn reader(&self, principal: &Principal) -> Result<Reader, ErrorBody> {
        let (holdings, now) = self.holdings(principal).await?;
        Ok(Reader {
            principal: principal.clone(),
            holdings,
            now,
        })
    }

    /// Whether the reader may use this read on this, as `authorize` says it, and where. No connection is asked for.
    fn reads(&self, reader: &Reader, name: &str, input: &str, number: &str) -> Option<Permit> {
        let inputs = Map::from_iter([(input.to_string(), json!(number))]);
        ledger_control::authorize_on(
            &reader.holdings,
            reader.now,
            &reader.principal,
            name,
            self.catalogue().group(name),
            &inputs,
        )
        .ok()
    }

    /// What is like a request that waits, for this reader: what is booked first, the newest on top. `look` is a session of the
    /// reader's, so that the papers it reads are those they see. Nothing for one that waits no more.
    pub(crate) async fn like_ones(
        &self,
        look: &mut Transaction<'static, Postgres>,
        reader: &Reader,
        number: &str,
    ) -> Result<Vec<Like>, ErrorBody> {
        let mine = sqlx::query(
            "select p.command, p.inputs, p.units, (p.moves -> 0 ->> 'amount_minor')::bigint from control.pending_command p \
              where p.business_id = $1::uuid and p.number = $2 and p.status = 'pending' and p.expires_at > clock_timestamp()",
        )
        .bind(&self.business)
        .bind(number)
        .fetch_optional(&mut **look)
        .await
        .map_err(database)?;
        let Some(mine) = mine else {
            return Ok(Vec::new());
        };
        let (command, inputs, units): (String, Value, Vec<String>) =
            (mine.get(0), mine.get(1), mine.get(2));
        let Some(handler) = self.catalogue().command(&command) else {
            return Ok(Vec::new());
        };
        let specs = handler.info().inputs;
        // the sum counts where it is a price. Where it is what goods cost it is left out for every reader: else the answer would
        // tell who may not read costs that two of them are equal
        let (priced, field) = match handler.moves() {
            handlers::Moves::Document => (true, None),
            handlers::Moves::Answer(field) => (true, Some(field)),
            _ => (false, None),
        };
        let sum: Option<i64> = mine.get::<Option<i64>, _>(3).filter(|_| priced);
        let dated = handler.dates() == Some(handlers::Dates::Entry);
        // its day, and from when to when that is: asked first and given as plain values. A time worked out inside the question isn't looked
        // up by the index under row security, and every paper of the shop would be read
        let (day, begins, ends): (Option<String>, Option<String>, Option<String>) =
            sqlx::query_as(sqlx::AssertSqlSafe(format!(
                "select d.day::text, (d.day::timestamp at time zone b.time_zone)::text, \
                        ((d.day + 1)::timestamp at time zone b.time_zone)::text \
                   from control.pending_command p join foundation.business b on b.id = p.business_id \
                  cross join lateral (select {ITS_DAY} as day) d \
                  where p.business_id = $1::uuid and p.number = $2",
            )))
            .bind(&self.business)
            .bind(number)
            .bind(dated)
            .fetch_one(&mut **look)
            .await
            .map_err(database)?;
        let mine = Mine {
            number,
            command: &command,
            specs: &specs,
            inputs: &inputs,
            units: &units,
            sum,
            dated,
            day: day.as_deref(),
        };
        let mut found = self.requests_like(look, reader, &mine).await?;
        if let (Some(begins), Some(ends), false) = (begins, ends, units.is_empty()) {
            let papers = self
                .papers_like(look, reader, &mine, field, &begins, &ends)
                .await?;
            for (paper, request) in papers {
                // approved, and named by its request already
                if !found
                    .iter()
                    .any(|one| one.request.is_some() && one.request == request)
                {
                    found.push(paper);
                }
            }
        }
        found.sort_by(|one, other| {
            let rank = |like: &Like| (!like.booked(), like.status != "pending");
            rank(one)
                .cmp(&rank(other))
                .then_with(|| other.at.cmp(&one.at))
                .then_with(|| other.number().cmp(one.number()))
        });
        Ok(found)
    }

    /// The requests: what waits still, asked on whatever day, as both would be booked; what was approved or rejected, of the same
    /// day; and one rejected under the same reference, on whatever day. Not what ran out, nor what its own asker
    /// took back. Where a person said no to their own agent, that is told: in a business of one there is no other no.
    async fn requests_like(
        &self,
        look: &mut Transaction<'static, Postgres>,
        reader: &Reader,
        mine: &Mine<'_>,
    ) -> Result<Vec<Like>, ErrorBody> {
        let sql = format!(
            "select p.number, p.status, p.inputs, p.units, p.command, a.code, x.code, coalesce(d.code, ''), {}, \
                    r.again, e.result ->> 'document' \
               from foundation.business b join control.pending_command p on p.business_id = b.id \
              cross join lateral (select coalesce(p.status = 'rejected' \
                    and lower(coalesce(p.inputs ->> 'outside_ref', p.inputs ->> 'reference')) = lower($8) \
                    and lower(coalesce(p.inputs ->> 'source', '')) = lower($9), false) as again) r \
               join foundation.actor a on a.business_id = p.business_id and a.id = p.proposed_by \
               left join foundation.actor x on x.business_id = p.business_id and x.id = p.on_behalf_of \
               left join foundation.actor d on d.business_id = p.business_id and d.id = p.decided_by \
               left join kernel.event e on p.status = 'committed' and e.business_id = p.business_id and e.id = p.decided_event_id \
              where b.id = $1::uuid and p.command = $4 and p.number <> $2 and p.units @> $5 and p.units <@ $5 \
                and (p.status = 'pending' and p.expires_at > clock_timestamp() or p.status = 'committed' \
                     or p.status = 'rejected' and p.decided_by <> p.proposed_by) \
                and (r.again or (($7::bigint is null or p.moves is null or (p.moves -> 0 ->> 'amount_minor')::bigint = $7) \
                     and (p.status = 'pending' or {ITS_DAY} = $6::date)))",
            moment("case when p.status = 'pending' then p.created_at else p.decided_at end")
        );
        let named = ["outside_ref", "reference"]
            .iter()
            .find_map(|name| mine.inputs[*name].as_str());
        let rows = sqlx::query(sqlx::AssertSqlSafe(sql))
            .bind(&self.business)
            .bind(mine.number)
            .bind(mine.dated)
            .bind(mine.command)
            .bind(mine.units)
            .bind(mine.day)
            .bind(mine.sum)
            .bind(named)
            .bind(mine.inputs["source"].as_str().unwrap_or_default())
            .fetch_all(&mut **look)
            .await
            .map_err(database)?;
        let papers: Vec<String> = rows
            .iter()
            .filter_map(|row| row.get::<Option<String>, _>(11))
            .collect();
        let papers = self.papers_seen(look, &papers).await?;
        let mut found = Vec::new();
        for row in rows {
            let (theirs, status): (String, String) = (row.get(0), row.get(1));
            let whose = Whose {
                proposer: row.get(5),
                person: row.get(6),
                units: row.get(3),
            };
            let finds = whose.made_by(&reader.principal)
                || self
                    .reads(reader, "approval.get", "request", &theirs)
                    .is_some_and(|permit| whose.units.iter().all(|unit| permit.reach.covers(unit)));
            let again: bool = row.get(10);
            let paper: Option<String> = row.get(11);
            let standing = paper.as_ref().and_then(|paper| papers.get(paper));
            let undone =
                standing.is_some_and(|status| matches!(status.as_str(), "reversed" | "voided"));
            if !finds || undone || !(again || mine.asks_as(&row.get(2))) {
                continue;
            }
            found.push(Like {
                by: if status == "pending" {
                    whose.proposer
                } else {
                    row.get(7)
                },
                again: again.then(|| row.get(4)),
                document: paper.filter(|paper| {
                    papers.contains_key(paper)
                        && self
                            .reads(reader, "document.get", "number", paper)
                            .is_some()
                }),
                request: Some(theirs),
                status,
                at: row.get(8),
                when: row.get(9),
            });
        }
        Ok(found)
    }

    /// The papers of these numbers that the session sees, with how they stand.
    async fn papers_seen(
        &self,
        look: &mut Transaction<'static, Postgres>,
        numbers: &[String],
    ) -> Result<BTreeMap<String, String>, ErrorBody> {
        if numbers.is_empty() {
            return Ok(BTreeMap::new());
        }
        let seen: Vec<(String, String)> = sqlx::query_as(
            "select w.number, w.status from kernel.document w where w.business_id = $1::uuid and w.number = any ($2)",
        )
        .bind(&self.business)
        .bind(numbers)
        .fetch_all(&mut **look)
        .await
        .map_err(database)?;
        Ok(seen.into_iter().collect())
    }

    /// The papers of a day that stand, each with the request it was approved by, if there was one.
    async fn papers_like(
        &self,
        look: &mut Transaction<'static, Postgres>,
        reader: &Reader,
        mine: &Mine<'_>,
        field: Option<&str>,
        begins: &str,
        ends: &str,
    ) -> Result<Vec<(Like, Option<String>)>, ErrorBody> {
        let sql = format!(
            "select e.seq, w.number, e.inputs, e.result ->> 'request', a.code, {} \
               from kernel.document w join foundation.business b on b.id = w.business_id \
               join kernel.event e on e.business_id = w.business_id and e.id = w.created_event_id \
               join foundation.actor a on a.business_id = e.business_id and a.id = e.actor_id \
              where w.business_id = $1::uuid and w.effective_at >= $3::text::timestamptz and w.effective_at < $4::text::timestamptz \
                and e.command = $2 and w.org_unit_id::text = any ($5) \
                and w.status not in ('reversed', 'voided') \
                and ($6::bigint is null or $6 = case when $7::text is null then w.total_minor else (e.result ->> $7)::bigint end) \
              order by e.seq, (w.number = e.result ->> 'document') desc, w.number",
            moment("e.recorded_at")
        );
        let rows = sqlx::query(sqlx::AssertSqlSafe(sql))
            .bind(&self.business)
            .bind(mine.command)
            .bind(begins)
            .bind(ends)
            .bind(mine.units)
            .bind(mine.sum)
            .bind(field)
            .fetch_all(&mut **look)
            .await
            .map_err(database)?;
        let (mut found, mut last) = (Vec::new(), 0i64);
        for row in rows {
            // a command that makes two papers is one thing done: its own paper stands for it
            let seq: i64 = row.get(0);
            let number: String = row.get(1);
            let may_read = self.reads(reader, "document.get", "number", &number);
            if seq == last || may_read.is_none() {
                continue;
            }
            last = seq;
            if mine.asks_as(&row.get(2)) {
                let paper = Like {
                    request: None,
                    document: Some(number),
                    status: "recorded".to_string(),
                    by: row.get(4),
                    at: row.get(5),
                    when: row.get(6),
                    again: None,
                };
                found.push((paper, row.get(3)));
            }
        }
        Ok(found)
    }

    /// The same for an answer about one request: `like`, where there is one.
    pub(crate) async fn like_ones_of(
        &self,
        principal: &Principal,
        number: &str,
    ) -> Result<Vec<Like>, ErrorBody> {
        let reader = self.reader(principal).await?;
        let mut look = self.session(principal).await?;
        let found = self.like_ones(&mut look, &reader, number).await?;
        look.rollback().await.map_err(database)?;
        Ok(found)
    }

    /// Nobody books the same twice for want of having seen it: what was booked since the page was read ends the press, and the page is
    /// shown again, once: the press of a page that was shown again decides. Asked under the business's write lock, in the transaction that books: of two presses in one second the second
    /// sees the first.
    pub(crate) async fn nothing_like_it_since(
        &self,
        tx: &mut Transaction<'static, Postgres>,
        pressed: &Pressed,
        number: &str,
    ) -> Result<(), ErrorBody> {
        if pressed.shown.iter().any(|seen| seen == READ_AGAIN) {
            return Ok(());
        }
        // for this one look the session sees what the person sees, not what the command's asker does
        sqlx::query("savepoint their_look")
            .execute(&mut **tx)
            .await
            .map_err(database)?;
        let reader = &pressed.reader;
        let sight = ledger_control::sight_on(&reader.holdings, reader.now, &reader.principal);
        self.seen_as(tx, &sight).await?;
        let found = self.like_ones(tx, reader, number).await?;
        sqlx::query("rollback to savepoint their_look")
            .execute(&mut **tx)
            .await
            .map_err(database)?;
        let unread = found
            .iter()
            .find(|one| one.booked() && !pressed.shown.iter().any(|seen| seen == one.number()));
        match unread {
            Some(one) => Err(ErrorBody::new(ErrorCode::Conflict, one.words())
                .with_rule(LIKE_ONE_SINCE, "access")),
            None => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn specs() -> Vec<InputSpec> {
        [
            ("location", InputKind::Code),
            ("lines", InputKind::Records),
            ("payments", InputKind::Records),
            ("party", InputKind::Code),
            ("method", InputKind::Code),
            ("amount", InputKind::Decimal),
            ("source", InputKind::Text),
            ("outside_ref", InputKind::Text),
            ("reference", InputKind::Text),
            ("of", InputKind::Code),
            ("shipping_tax_code", InputKind::Code),
            ("note", InputKind::Text),
            ("reason", InputKind::Choice),
            ("effective_at", InputKind::Time),
            ("kind", InputKind::Choice),
        ]
        .into_iter()
        .map(|(name, kind)| InputSpec::new(name, kind, false, ""))
        .collect()
    }

    /// The same sale with these inputs beside it, or in their place.
    fn sale(other: Value) -> Value {
        let mut sale = json!({"location": "LOC-BUGIS", "payments": [{"method": "cash", "amount": "118.00"}],
            "lines": [{"sku": "SHOE-38", "quantity": "1", "unit_price": "59.00"}, {"sku": "SHOE-39", "quantity": "1", "unit_price": "59.00"}]});
        for (name, value) in other.as_object().unwrap() {
            sale[name] = value.clone();
        }
        sale
    }

    fn like(one: Value, other: Value) -> bool {
        let there = alike(&specs(), &one, &other);
        assert_eq!(
            there,
            alike(&specs(), &other, &one),
            "either way: {one} {other}"
        );
        there
    }

    /// So many booked, the newest first, and one that waits.
    fn booked_and_one_waits(times: usize) -> Vec<Like> {
        let one = |number: String, status: &str| Like {
            request: (status == "pending").then(|| number.clone()),
            document: (status != "pending").then_some(number),
            status: status.into(),
            by: "lee".into(),
            at: "2026-12-28T06:02:00Z".into(),
            when: "today at 14:02".into(),
            again: None,
        };
        let mut found: Vec<Like> = (0..times)
            .map(|n| one(format!("S-{:06}", 812 - n), "recorded"))
            .collect();
        found.push(one("APR-000007".into(), "pending"));
        found
    }

    /// A café sells the same coffee all day: one line for all of them, and what waits still is read beside it.
    #[test]
    fn many_booked_are_one_line() {
        let mut few = json!({});
        tell(&booked_and_one_waits(9), &mut few);
        assert_eq!(few["like_more"], 7, "{few}");
        assert_eq!(
            few["like"][0]["words"],
            "Like S-000812, recorded by lee today at 14:02"
        );
        let mut many = json!({});
        tell(&booked_and_one_waits(200), &mut many);
        assert_eq!(
            many["like"][0]["words"],
            "Like it 200 times the same day, last S-000812 today at 14:02"
        );
        assert_eq!(
            (&many["like"][0]["times"], &many["like"][0]["document"]),
            (&json!(200), &json!("S-000812"))
        );
        assert_eq!(
            many["like"][1]["words"],
            "Like APR-000007, asked by lee today at 14:02: it waits too"
        );
        assert!(
            many["like"][2].is_null() && many["like_more"].is_null(),
            "{many}"
        );
        // the page's form carries all that are booked, each by its number
        assert_eq!(booked(&booked_and_one_waits(200)).len(), 200);
    }

    #[test]
    fn a_sale_is_known_by_its_goods() {
        for same in [
            json!({}),
            json!({"payments": [{"method": "card", "amount": "118.00"}]}),
            json!({"effective_at": "2026-12-24T10:00:00+08:00"}),
            json!({"note": "the second time"}),
            json!({"party": "P-AMY"}),
            json!({"source": "web", "outside_ref": "1001"}),
            json!({"location": "loc-bugis"}),
            // another order, small letters, a discount written into the price, two lines of one size
            json!({"lines": [{"sku": "shoe-39", "quantity": "1.0", "unit_price": "60.00", "discount": "1.00"},
                             {"sku": "SHOE-38", "quantity": "0.5"}, {"sku": "SHOE-38", "quantity": "0.5"}]}),
        ] {
            assert!(like(sale(json!({})), sale(same.clone())), "{same}");
        }
        for other in [
            json!({"location": "LOC-BACK"}),
            json!({"lines": [{"sku": "SHOE-38", "quantity": "2"}]}),
            json!({"lines": [{"sku": "SHOE-38", "quantity": "1"}, {"sku": "SHOE-40", "quantity": "1"}]}),
            json!({"lines": [{"sku": "SHOE-38", "quantity": "1"}, {"sku": "SHOE-39", "quantity": "2"}]}),
        ] {
            assert!(!like(sale(json!({})), sale(other.clone())), "{other}");
        }
    }

    #[test]
    fn two_that_name_something_else_are_two() {
        for (one, other) in [
            (json!({"party": "P-AMY"}), json!({"party": "P-BEN"})),
            (
                json!({"source": "web", "outside_ref": "1001"}),
                json!({"source": "web", "outside_ref": "1002"}),
            ),
            (json!({"of": "S-000001"}), json!({"of": "S-000002"})),
            // damaged and found are two things, whatever stands beside them
            (json!({"reason": "damaged"}), json!({"reason": "found"})),
        ] {
            assert!(
                !like(sale(one.clone()), sale(other.clone())),
                "{one} {other}"
            );
        }
        assert!(like(
            sale(json!({"shipping_tax_code": "SR"})),
            sale(json!({"shipping_tax_code": "ZR"}))
        ));
    }

    /// Goods given back against goods taken: the same lines, the other way round.
    #[test]
    fn an_exchange_the_other_way_round_is_another() {
        let swap = |back: &str, out: &str| json!({"of": "S-000001", "returns": [{"sku": back, "quantity": "1"}], "lines": [{"sku": out, "quantity": "1"}]});
        assert!(like(swap("A", "B"), swap("A", "B")));
        assert!(!like(swap("A", "B"), swap("B", "A")));
    }

    #[test]
    fn all_that_is_left_of_a_paper_is_like_its_lines() {
        let all = json!({"of": "S-000001"});
        let named = json!({"of": "S-000001", "lines": [{"sku": "SHOE-38", "quantity": "1"}]});
        assert!(like(all.clone(), named.clone()));
        assert!(!like(json!({"of": "S-000002"}), named.clone()));
        assert!(!like(json!({}), named));
    }

    #[test]
    fn without_goods_the_inputs_decide_but_no_free_words() {
        let paid = |other: Value| {
            let mut paid = json!({"party": "P-AMY", "amount": "50.00", "method": "bank"});
            for (name, value) in other.as_object().unwrap() {
                paid[name] = value.clone();
            }
            paid
        };
        for same in [
            json!({"note": "again"}),
            json!({"amount": "50"}),
            json!({"method": "cash"}),
            json!({"reference": "FAST-1"}),
        ] {
            assert!(
                like(paid(json!({"note": "first"})), paid(same.clone())),
                "{same}"
            );
        }
        assert!(!like(paid(json!({})), paid(json!({"amount": "50.01"}))));
        assert!(!like(paid(json!({})), paid(json!({"amount": null}))));
        assert!(!like(
            paid(json!({"reference": "FAST-1"})),
            paid(json!({"reference": "FAST-2"}))
        ));
    }

    #[test]
    fn an_entry_is_known_by_its_lines_in_any_order() {
        let entry = |minor: i64, turned: bool, words: &str| {
            let mut lines = vec![
                json!({"account": "CASH", "amount_minor": minor, "currency": "SGD", "description": words}),
                json!({"account": "SALES", "amount_minor": -minor, "currency": "SGD"}),
            ];
            if turned {
                lines.reverse();
            }
            json!({"kind": "money", "lines": lines})
        };
        assert!(like(entry(100, false, "one"), entry(100, true, "two")));
        assert!(!like(entry(100, false, ""), entry(101, false, "")));
    }

    fn one(number: &str, status: &str, document: Option<&str>) -> Like {
        Like {
            request: (status != "recorded").then(|| number.to_string()),
            document: document.map(str::to_string),
            status: status.to_string(),
            by: "lee".to_string(),
            at: "2026-12-28T06:02:00Z".to_string(),
            when: "today at 14:02".to_string(),
            again: None,
        }
    }

    #[test]
    fn it_is_said_in_one_sentence() {
        let mut order = one("APR-000031", "rejected", None);
        order.when = "on 27 December 2026 at 14:02".to_string();
        order.again = Some("sale.record".to_string());
        for (like, words) in [
            (
                one("APR-000012", "committed", Some("S-000123")),
                "Like APR-000012, approved by lee today at 14:02 (S-000123)",
            ),
            (
                one("APR-000012", "pending", None),
                "Like APR-000012, asked by lee today at 14:02: it waits too",
            ),
            (
                one("APR-000012", "rejected", None),
                "Like APR-000012, rejected by lee today at 14:02",
            ),
            (
                one("", "recorded", Some("S-000123")),
                "Like S-000123, recorded by lee today at 14:02",
            ),
            (
                order,
                "This order was rejected by lee on 27 December 2026 at 14:02 (APR-000031)",
            ),
        ] {
            assert_eq!(like.words(), words);
        }
    }

    #[test]
    fn three_are_named_and_the_rest_are_counted() {
        let found: Vec<Like> = (1..=5)
            .map(|n| one(&format!("APR-{n:06}"), "committed", None))
            .collect();
        let mut answer = json!({});
        tell(&found[..3], &mut answer);
        assert_eq!(answer["like"].as_array().unwrap().len(), 3);
        assert!(answer["like_more"].is_null());
        tell(&found, &mut answer);
        assert_eq!(answer["like"].as_array().unwrap().len(), 3);
        assert_eq!(answer["like_more"], 2);
        // the form carries them all: a press must not be sent back for one that was only counted
        assert_eq!(booked(&found).len(), 5);
        let mut nothing = json!({"request": "APR-000001"});
        tell(&[], &mut nothing);
        assert_eq!(nothing, json!({"request": "APR-000001"}));
        let held = ErrorBody::new(ErrorCode::NeedsApproval, "over 500.00");
        assert_eq!(with_like_ones(held.clone(), &[], "APR-000009"), held);
        assert_eq!(
            with_like_ones(held, &found, "APR-000009").message,
            "over 500.00. Like APR-000001, approved by lee today at 14:02. And 4 more. If this is the same again, take it back: \
             tql approval reject --request APR-000009"
        );
    }
}
