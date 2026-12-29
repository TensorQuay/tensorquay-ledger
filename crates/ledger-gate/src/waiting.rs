//! `approval.list` (milestone M8): what waits for a decision, and for whom. A person learned of a request only from who asked for
//! it, and after seven days it expired.
//!
//! No rule of its own: what is shown is what `approval.get` answers the same principal (`Gate::found`), and `yours` is the gate's
//! own answer to an approval (`Gate::may_decide`), as things stand now. No input, no reason and no customer's name is in it: those
//! are `approval.get`'s, with its classes.
use super::*;
use sqlx::Row;

/// How many requests one answer looks at, at most: somebody who may see none of them must not have every request ever read.
pub(crate) const MOST_LOOKED_AT: usize = 1000;
/// The same for the status, which is asked every few seconds: judging one takes up to half a millisecond.
pub(crate) const MOST_FOR_THE_STATUS: usize = 30;
/// How many are read at a time.
const STEP: i64 = 100;
/// Past this many that wait for one person the number isn't the point.
const MOST_COUNTED: usize = 10;

/// What an agent's answer always says: it may not see all that waits for its person, and must not take that for nothing.
const ONLY_WHAT_IT_SEES: &str =
    "Only the requests this agent may see: your person sees all of theirs with `tql approval list`";

/// The person an agent acts for, as they would ask themselves; none for anybody else.
fn person_of(principal: &Principal) -> Option<Principal> {
    (principal.kind == "agent")
        .then_some(principal.on_behalf_of.as_ref())
        .flatten()
        .map(|person| Principal {
            actor: person.clone(),
            kind: "person".to_string(),
            on_behalf_of: None,
        })
}

/// Whether somebody may decide a request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum May {
    No,
    Yes,
    /// They, or their agent, asked for it, and nobody else could decide it (M8).
    Alone,
}

impl May {
    pub(crate) fn decides(&self) -> bool {
        *self != May::No
    }
}

/// A request as the list reads it: its facts, and `asked`, which has the shape of `control.open_request`.
struct Listed {
    number: String,
    whose: Whose,
    asked: Value,
    expires_at: String,
}

impl Gate {
    /// Up to `STEP` requests of a status after a number, in the list's order: what waits by when it expires, what is decided the
    /// last first. One past its time has expired, though the job hasn't closed it yet.
    async fn requests_after(
        &self,
        status: &str,
        after: Option<&str>,
    ) -> Result<Vec<Listed>, ErrorBody> {
        let order = if status == "pending" {
            (
                "(t.at, t.number) > (select z.at, z.number from t z where z.number = $3)",
                "t.at, t.number",
            )
        } else {
            (
                "(t.at, t.number) < (select z.at, z.number from t z where z.number = $3)",
                "t.at desc, t.number desc",
            )
        };
        // both are texts of this program: nothing of the question is in them
        let sql = format!(
            "with t as ( \
               select p.*, case when p.status = 'pending' and p.expires_at <= clock_timestamp() then 'expired' else p.status end as now_is, \
                      case when $2 = 'pending' then p.expires_at else coalesce(p.decided_at, p.expires_at) end as at \
                 from control.pending_command p where p.business_id = $1::uuid) \
             select t.number, a.code, x.code, t.units, t.expires_at::text, \
                    jsonb_build_object('request', t.number, 'status', t.now_is, 'command', t.command, 'inputs', t.inputs, \
                      'proposer', a.code, 'proposer_kind', a.kind, 'person', x.code, 'rules', t.rules, 'units', t.units, \
                      'active', a.status = 'active' and coalesce(x.status, 'active') = 'active', 'expired', t.now_is = 'expired') \
               from t join foundation.actor a on a.business_id = t.business_id and a.id = t.proposed_by \
               left join foundation.actor x on x.business_id = t.business_id and x.id = t.on_behalf_of \
              where t.now_is = $2 and ($3::text is null or {}) order by {} limit $4",
            order.0, order.1
        );
        let rows = sqlx::query(sqlx::AssertSqlSafe(sql))
            .bind(&self.business)
            .bind(status)
            .bind(after)
            .bind(STEP)
            .fetch_all(&self.pool)
            .await
            .map_err(database)?;
        Ok(rows
            .iter()
            .map(|row| Listed {
                number: row.get(0),
                whose: Whose {
                    proposer: row.get(1),
                    person: row.get(2),
                    units: row.get(3),
                },
                expires_at: row.get(4),
                asked: row.get(5),
            })
            .collect())
    }

    /// Whether the principal may decide a request now: they find it with the command that approves, and may run what it holds.
    async fn decides_this(
        &self,
        principal: &Principal,
        one: &Listed,
        others: &Others,
    ) -> Result<May, ErrorBody> {
        if !pending(&one.asked)
            || self.cannot_run(&one.asked).is_some()
            || !self
                .found(principal, "approval.approve", &one.number, &one.whose)
                .await?
        {
            return Ok(May::No);
        }
        may(self
            .may_decide(principal, &one.number, &one.asked, others)
            .await)
    }

    /// The same of one request by its number, for the approval page; none when it waits no more, as it is decided or past its time.
    /// One this version can't run is shown to who may reject it.
    pub(crate) async fn decides(
        &self,
        principal: &Principal,
        number: &str,
    ) -> Result<Option<May>, ErrorBody> {
        let mut look = self.session(principal).await?;
        let asked = kernel_call(
            &mut look,
            "select control.open_request($1 #>> '{}')",
            json!(number),
        )
        .await?;
        look.rollback().await.map_err(database)?;
        if !pending(&asked) {
            return Ok(None);
        }
        if self.cannot_run(&asked).is_some() {
            let ends = self.finds(principal, "approval.reject", number).await?;
            return Ok(Some(if ends { May::Yes } else { May::No }));
        }
        if !self.finds(principal, "approval.approve", number).await? {
            return Ok(Some(May::No));
        }
        may(self
            .may_decide(principal, number, &asked, &Others::default())
            .await)
        .map(Some)
    }

    /// Who could decide a request now, by code: for the page of one who can't.
    pub(crate) async fn deciders(&self, number: &str) -> Result<Vec<String>, ErrorBody> {
        let mut look = self.unsigned().await?;
        let asked = kernel_call(
            &mut look,
            "select control.open_request($1 #>> '{}')",
            json!(number),
        )
        .await?;
        look.rollback().await.map_err(database)?;
        self.approvers_now(number, &asked).await
    }

    /// `approval.list`.
    pub(crate) async fn requests_listed(
        &self,
        principal: &Principal,
        inputs: &Map<String, Value>,
    ) -> Result<Value, ErrorBody> {
        let invalid = |message: String| ErrorBody::new(ErrorCode::Invalid, message);
        let status = inputs
            .get("status")
            .and_then(Value::as_str)
            .unwrap_or("pending");
        if !STATUSES.contains(&status) {
            return Err(invalid(format!(
                "status is {status}: it is one of {}",
                STATUSES.join(", ")
            )));
        }
        let limit = inputs.get("limit").and_then(Value::as_i64).unwrap_or(50);
        if !(1..=100).contains(&limit) {
            return Err(invalid(format!(
                "limit is {limit}: a page holds 1 to 100 requests"
            )));
        }
        let mut after = None;
        if let Some(cursor) = inputs.get("cursor").and_then(Value::as_str) {
            // of a request that isn't there the page would be empty, and read as "nothing waits"
            let number = cursor.strip_prefix(CURSOR_PREFIX).unwrap_or_default();
            if self.whose(number).await?.is_none() {
                return Err(invalid(
                    "cursor is not one this service gave: use next_cursor as it came".into(),
                ));
            }
            after = Some(number.to_string());
        }
        let rules = self.rules().await?;
        let (mut shown, mut looked_at, mut more) = (Vec::new(), 0, false);
        let others = Others::default();
        let reader = self.reader(principal).await?;
        'pages: loop {
            let page = self.requests_after(status, after.as_deref()).await?;
            let last = (page.len() as i64) < STEP;
            for one in page {
                // cut after the rule, never before it: a page of fifty is fifty one may see
                if shown.len() as i64 == limit || looked_at == MOST_LOOKED_AT {
                    more = true;
                    break 'pages;
                }
                looked_at += 1;
                after = Some(one.number.clone());
                let theirs = self
                    .found(principal, "approval.get", &one.number, &one.whose)
                    .await?;
                if theirs {
                    shown.push(
                        self.request_line(&reader, principal, &one, &rules, &others)
                            .await?,
                    );
                }
            }
            if last {
                break;
            }
        }
        let mut answer = json!({"requests": shown});
        if principal.kind == "agent" {
            answer["note"] = json!(ONLY_WHAT_IT_SEES);
        }
        if more && let Some(number) = after {
            answer["next_cursor"] = json!(format!("{CURSOR_PREFIX}{number}"));
        }
        Ok(answer)
    }

    /// One request, as the list says it.
    async fn request_line(
        &self,
        reader: &alike::Reader,
        principal: &Principal,
        one: &Listed,
        rules: &Value,
        others: &Others,
    ) -> Result<Value, ErrorBody> {
        let command = one.asked["command"].as_str().unwrap_or_default();
        let held: Vec<Value> = one.asked["rules"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|code| rule_said(a_list(&rules["rules"]).map_or(&[][..], Vec::as_slice), code))
            .collect();
        let mut tx = self.session(principal).await?;
        let like = self.like_ones(&mut tx, reader, &one.number).await?;
        // a day nobody can read is the approval's to refuse, not the list's
        let inputs = match self.catalogue().command(command) {
            // the day it will stand on, also where the request named none
            Some(handler) => as_asked(
                &mut tx,
                &self.business,
                handler,
                &one.number,
                &one.asked["inputs"],
            )
            .await
            .map_or_else(|_| one.asked["inputs"].clone(), |asked| asked.inputs),
            None => one.asked["inputs"].clone(),
        };
        let day = the_day_of(&mut tx, &self.business, &inputs)
            .await
            .ok()
            .flatten()
            .filter(|day| day.ago != 0);
        tx.rollback().await.map_err(database)?;
        let waits = pending(&one.asked);
        let yours = self.decides_this(principal, one, others).await?;
        let mut line = json!({
            "request": one.number,
            "status": one.asked["status"],
            "command": command,
            "summary": self.catalogue().command(command).map(|handler| handler.info().summary),
            "asked_by": one.whose.proposer,
            "asked_for": one.whose.person,
            "rules": held,
            "expires_at": one.expires_at,
            "expires": self.on_its_clock(&json!(one.expires_at)).await?,
            "yours": yours.decides(),
        });
        if matches!(yours, May::Alone) {
            line["nobody_else"] = json!(true);
        }
        // a person asks their agent what waits for them: it may say so, and decides nothing
        if let Some(person) = person_of(principal) {
            let theirs = self.decides_this(&person, one, others).await?;
            line["your_person"] = json!(theirs.decides());
            if matches!(theirs, May::Alone) {
                line["nobody_else"] = json!(true);
            }
        }
        if let Some(problem) = self.cannot_run(&one.asked) {
            line["problem"] = json!(problem);
        }
        if let Some(day) = day {
            line["day"] = json!(day.words);
        }
        alike::tell(&like, &mut line);
        if waits && let Some(public) = &self.public {
            line["approval_url"] = json!(format!("{public}/approve/{}", one.number));
        }
        Ok(line)
    }

    /// How many requests wait for this person's decision, up to `MOST_COUNTED`, among the first `most` to expire; nothing when none
    /// does, and "or more" when not all were looked at. Of an agent, those it sees that wait for its person, under a name of their own: nobody shall read them as
    /// the agent's to decide.
    pub(crate) async fn waiting_for(
        &self,
        principal: &Principal,
        answer: &mut Value,
        most: usize,
    ) -> Result<(), ErrorBody> {
        let (name, decides) = match person_of(principal) {
            Some(person) => ("waiting_for_your_person", person),
            None if principal.kind == "person" => ("waiting", principal.clone()),
            None => return Ok(()),
        };
        let (mut count, mut looked_at, mut more, mut after) = (0, 0, false, None);
        // who may approve is asked once for this answer: the status is asked every few seconds
        let others = Others::default();
        'pages: loop {
            let page = self.requests_after("pending", after.as_deref()).await?;
            let last = (page.len() as i64) < STEP;
            for one in page {
                if looked_at == most {
                    more = true;
                    break 'pages;
                }
                looked_at += 1;
                after = Some(one.number.clone());
                // an agent counts what it finds itself, and nothing else
                let sees = principal.kind == "person"
                    || self
                        .found(principal, "approval.get", &one.number, &one.whose)
                        .await?;
                if sees && self.decides_this(&decides, &one, &others).await?.decides() {
                    count += 1;
                }
                if count == MOST_COUNTED {
                    more = true;
                    break 'pages;
                }
            }
            if last {
                break;
            }
        }
        // not looked at to the end, "none" isn't known: it is said as 0 or more, never by silence
        if count > 0 || more {
            answer[name] = json!(count);
        }
        if more {
            answer[format!("{name}_or_more")] = json!(true);
        }
        Ok(())
    }
}

/// The states a request is listed by.
const STATUSES: [&str; 5] = ["pending", "committed", "refused", "rejected", "expired"];

/// What the gate says no to is a no, whatever its reason: one request nobody can judge must not take the list, the status and the
/// description down for everybody. Only a fault of the service or its database is one.
pub(crate) fn may(asked: Result<bool, ErrorBody>) -> Result<May, ErrorBody> {
    match asked {
        Ok(true) => Ok(May::Alone),
        Ok(false) => Ok(May::Yes),
        Err(error) if error.code == ErrorCode::Error => Err(error),
        Err(_) => Ok(May::No),
    }
}

/// A rule that holds a request, by its code: its words, and the sentence it was set with, where it has one (M8). One
/// retired since has neither.
pub(crate) fn rule_said(live: &[Value], code: &Value) -> Value {
    let rule = live.iter().find(|rule| rule["code"] == *code);
    let words = rule.map(|rule| rule["words"].clone()).or_else(|| {
        code.as_str()
            .and_then(rules::own_words)
            .map(|words| json!(words))
    });
    let mut said = json!({"code": code, "words": words});
    if let Some(rule) = rule
        && let Some(sentence) = rules::sentence(rule)
    {
        said["sentence"] = json!(sentence);
        // a sentence may say less than its rule does: whoever approves can compare
        said["worked_out"] = rule["worked_out"].clone();
    }
    said
}
