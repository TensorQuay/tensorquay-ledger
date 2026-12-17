//! The guided set-up's reads (milestone M7, task 7b, part 2; design `m7-shared-services.md`, "`tql setup` reaches the
//! set-up by three reads"): the questions, one line's answer, and the plan of whole answers, from
//! `ledger-control::setup`, with the business's name, its tomorrow and its offset. They change nothing: the set-up is
//! made by `profile.apply` and `journal.post`, as the person who runs it.

use crate::{Gate, database, offset_text};
use ledger_api::{ErrorBody, ErrorCode};
use ledger_control::files::Fault;
use ledger_control::setup::{CURRENCIES, Given, QUESTIONS, answer_line, plan_of};
use serde_json::{Map, Value, json};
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
        let plan = plan_of(text(inputs, "answers"), &clock.name, &clock.utc_offset)
            .map_err(|faults| refused(&faults))?;
        let openings: Vec<Value> = plan
            .openings
            .iter()
            .map(|opening| json!({"key": opening.key, "command": "journal.post", "inputs": opening.inputs}))
            .collect();
        Ok(
            json!({"business": clock.name, "digest": plan.digest, "profile": plan.profile,
                  "openings": openings, "next": plan.next}),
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
