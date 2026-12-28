//! The guided set-up's reads (milestone M7, task 7b, part 2; design `m7-shared-services.md`, "`tql setup` reaches the
//! set-up by three reads"): the questions, one line's answer, and the plan of whole answers, from
//! `ledger-control::setup`, with the business's name, its tomorrow and its offset. They change nothing: the set-up is
//! made by `profile.apply` and `journal.post`, as the person who runs it.

use crate::{Gate, database, offset_text};
use ledger_api::{ErrorBody, ErrorCode};
use ledger_control::files::Fault;
use ledger_control::setup::{
    CURRENCIES, Found, Given, PAPERS, QUESTIONS, Unset, answer_line, plan_in,
};
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha512};
use sqlx::Row;

/// The business by its own clock: its name, its time zone, today and tomorrow there, and its offset now.
pub(crate) struct Clock {
    pub(crate) name: String,
    pub(crate) time_zone: String,
    pub(crate) today: String,
    pub(crate) tomorrow: String,
    pub(crate) utc_offset: String,
}

impl Gate {
    /// The business by its own clock (M7, task 7b: what `status.get` names, and what the set-up needs).
    pub(crate) async fn business_clock(&self) -> Result<Clock, ErrorBody> {
        let row = sqlx::query(
            "select b.name, b.time_zone, ((pg_catalog.now() at time zone b.time_zone)::date)::text, \
                    (((pg_catalog.now() at time zone b.time_zone)::date) + 1)::text, \
                    extract(epoch from (pg_catalog.now() at time zone b.time_zone) \
                                       - (pg_catalog.now() at time zone 'UTC'))::int8 \
               from foundation.business b where b.id = $1::uuid",
        )
        .bind(&self.business)
        .fetch_one(&self.pool)
        .await
        .map_err(database)?;
        Ok(Clock {
            name: row.get(0),
            time_zone: row.get(1),
            today: row.get(2),
            tomorrow: row.get(3),
            utc_offset: offset_text(row.get::<i64, _>(4)),
        })
    }

    /// `setup.questions`: the questions in order, each with its default (the first day's: tomorrow by the business's
    /// clock) and how one line answers it; and the currencies the set-up knows.
    pub(crate) async fn setup_questions(&self) -> Result<Value, ErrorBody> {
        let clock = self.business_clock().await?;
        let questions: Vec<Value> = QUESTIONS
            .iter()
            .map(|question| {
                let default = match question.default {
                    Given::Nothing => Value::Null,
                    Given::Text(words) => json!(words),
                    Given::Tomorrow => json!(clock.tomorrow),
                };
                json!({"code": question.code, "asked": question.asked, "shape": question.shape.word(),
                       "default": default, "form": question.form})
            })
            .collect();
        let currencies: Vec<&str> = CURRENCIES.iter().map(|(code, _)| *code).collect();
        Ok(json!({"questions": questions, "currencies": currencies}))
    }

    /// `setup.answer`: the answers so far with one line's answer to one question in them, and the answer as read; or
    /// refused, naming the question and why.
    pub(crate) async fn setup_answer(
        &self,
        inputs: &Map<String, Value>,
    ) -> Result<Value, ErrorBody> {
        let clock = self.business_clock().await?;
        let question = text(inputs, "question");
        answer_line(
            text(inputs, "answers"),
            question,
            text(inputs, "line"),
            &clock.tomorrow,
        )
        .map(
            |(answers, answer)| json!({"question": question, "answer": answer, "answers": answers}),
        )
        .map_err(|faults| refused(&faults))
    }

    /// `setup.plan`: what whole answers come to for this business; or refused, naming each question at fault.
    pub(crate) async fn setup_plan(&self, inputs: &Map<String, Value>) -> Result<Value, ErrorBody> {
        let clock = self.business_clock().await?;
        let whole = text(inputs, "answers");
        // the packs that are there: with the stock pack a place is a location, with the sales pack the sales are set up (M8)
        let packs: Vec<String> = sqlx::query_scalar(
            "select code from control.pack where business_id = $1::uuid and state = 'installed' order by code",
        )
        .bind(&self.business)
        .fetch_all(&self.pool)
        .await
        .map_err(database)?;
        // the settings of those packs that have no default and that nobody has set, in the order they came (an
        // event's id is in the order of time). Settings are seen only by a session that names the business
        let mut look = self.unsigned().await?;
        let unset: Vec<(String, String, String, bool)> = sqlx::query_as(
            "select d.code, d.label, d.shape, d.from_a_date from control.pack_object o \
               join control.setting_def d on d.business_id = o.business_id and d.code = o.object_code \
              where o.business_id = $1::uuid and o.object_kind = 'setting' and o.retired_event_id is null \
                and d.default_value is null \
                and not control.setting_in_force(d.business_id, d.code) \
              order by o.event_id",
        )
        .bind(&self.business)
        .fetch_all(&mut *look)
        .await
        .map_err(database)?;
        // said that it isn't registered for tax: it needs no papers that show a number (M8)
        let not_registered: bool = sqlx::query_scalar(
            "select coalesce(control.setting_on('tax.registered', $1::date) ->> 'value' = 'false', false)",
        )
        .bind(&clock.today)
        .fetch_one(&mut *look)
        .await
        .map_err(database)?;
        look.rollback().await.map_err(database)?;
        let has = |pack: &str| packs.iter().any(|code| code == pack);
        let found = Found {
            stock: has("stock"),
            sales: has("sales"),
            papers: PAPERS
                .iter()
                .find(|(country, papers, _)| !not_registered && has(country) && !has(papers))
                .map(|(_, _, file)| *file),
            unset: unset
                .into_iter()
                .map(|(code, label, shape, from_a_date)| Unset {
                    code,
                    label,
                    shape,
                    from_a_date,
                })
                .collect(),
        };
        let plan = plan_in(whole, &clock.name, &clock.utc_offset, &found)
            .map_err(|faults| refused(&faults))?;
        // the same answers come to more once a pack is there: the profile they make then is applied under a key of its own.
        // The 2: until 25 December 2026 they made a role too, so what they make now is not what the old key was used for
        let profile_key = if found == Found::default() {
            format!("setup:{}:profile2", &plan.digest[..32])
        } else {
            // of any number of packs, in the length a key may have
            let of_packs = Sha512::digest(packs.join("+").as_bytes());
            let short: String = of_packs
                .iter()
                .take(8)
                .map(|byte| format!("{byte:02x}"))
                .collect();
            format!("setup:{}:profile2:{short}", &plan.digest[..32])
        };
        let openings: Vec<Value> = plan
            .openings
            .iter()
            .map(|opening| json!({"key": opening.key, "command": "journal.post", "inputs": opening.inputs}))
            .collect();
        Ok(
            json!({"business": clock.name, "digest": plan.digest, "profile": plan.profile,
                  "profile_key": profile_key, "openings": openings, "next": plan.next}),
        )
    }
}

fn text<'a>(inputs: &'a Map<String, Value>, name: &str) -> &'a str {
    inputs.get(name).and_then(Value::as_str).unwrap_or_default()
}

/// Faults as one refusal, each named by its question.
fn refused(faults: &[Fault]) -> ErrorBody {
    let words: Vec<String> = faults.iter().map(ToString::to_string).collect();
    ErrorBody::new(ErrorCode::Invalid, words.join("; "))
}
