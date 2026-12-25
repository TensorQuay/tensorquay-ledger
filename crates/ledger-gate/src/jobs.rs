//! The jobs (milestone M6, task 1; design `m6-foundation-exit.md`, sections 5 and 6; decision 0010): work nobody asks
//! for by a command, done by the service as the actor `job`. One worker at a time per kind holds a session advisory
//! lock on a connection of its own; a worker that dies loses its session, and its lock with it. Each run is recorded in
//! `control.job_run`. Every write of a job is a command with a key, so a second run of the same work is a replay.

use crate::{Gate, Principal, database};
use ledger_api::{CommandRequest, ErrorBody, ErrorCode};
use serde_json::{Value, json};
use sqlx::Acquire;

/// The commands only the job may run (M6, task 2): the gate refuses them to anyone else, rule `job.only`.
pub const JOB_ONLY: [&str; 3] = ["reconcile.report", "audit.checkpoint", "key.report"];

/// The core's kinds of job, in the order a pass runs them (M8, task 2c: a registry, the modules' after these): holds and
/// requests past their time (M2 task 4, M4 task 6); follow-ups and rechecks due (M5 tasks 7 and 9); every balance
/// against its entry lines, nightly at 02:00 business time, and the whole chain verified and the verification recorded,
/// nightly at 02:30 (M6, task 2); the files nobody finished ended, nightly at 02:15 (M8).
pub const CORE_JOB_KINDS: [&str; 5] = [
    "expire",
    "follow-up",
    "reconcile",
    "clear-imports",
    "verify",
];

/// An imported file nobody has touched for so many days is ended by the nightly job, and its rows go (M8).
pub const UNFINISHED_IMPORT_DAYS: i32 = 30;

/// A run that did nothing, of a job of every tick, is kept so many days (M8).
pub const EMPTY_RUN_DAYS: i32 = 30;
/// One that failed, so many.
pub const FAILED_RUN_DAYS: i32 = 365;
/// So many of them go in one statement, each a transaction of its own, for so long a night; the rest goes the next night (M8). A shop
/// that is upgraded late has hundreds of thousands, more than one statement deletes within its limit.
pub(crate) const CLEAR_PART: i32 = 20_000;
pub(crate) const CLEAR_FOR: std::time::Duration = std::time::Duration::from_secs(60);

/// The hour of one of the core's nightly kinds, in the business's time zone; `None` for a kind that runs at every tick.
fn core_nightly_at(kind: &str) -> Option<&'static str> {
    match kind {
        "reconcile" => Some("02:00"),
        "clear-imports" => Some("02:15"),
        "verify" => Some("02:30"),
        _ => None,
    }
}

/// The kind a word names among `kinds`, or the words that say which kinds there are.
pub fn job_kind(kinds: &[&'static str], word: &str) -> Result<&'static str, String> {
    kinds
        .iter()
        .copied()
        .find(|kind| *kind == word)
        .ok_or_else(|| {
            format!(
                "{word:?} is not a kind of job; the kinds are {}",
                kinds.join(", ")
            )
        })
}

/// What a call of `run_job` did.
#[derive(Debug, Clone, PartialEq)]
pub enum JobRun {
    /// Another worker holds this kind now: nothing was done or recorded.
    Busy,
    /// A run, recorded: its id, how it ended (`done` or `failed`) and what it did.
    Ran {
        id: String,
        status: String,
        outcome: Value,
    },
}

impl Gate {
    /// The kinds of job this gate runs, in the order of a pass: the core's, then each module's, modules by name.
    pub fn job_kinds(&self) -> Vec<&'static str> {
        CORE_JOB_KINDS
            .into_iter()
            .chain(self.modules.job_kinds())
            .collect()
    }

    /// The hour of a kind that runs nightly; `None` for one of every tick. Invalid input for a kind the gate does not run.
    fn nightly_at(&self, kind: &str) -> Result<Option<&'static str>, ErrorBody> {
        if CORE_JOB_KINDS.contains(&kind) {
            return Ok(core_nightly_at(kind));
        }
        self.module_job(kind).map(|job| job.nightly_at())
    }

    /// A module's job of a kind, or invalid input naming the kinds there are.
    fn module_job(&self, kind: &str) -> Result<&dyn crate::module::Job, ErrorBody> {
        self.modules
            .jobs()
            .iter()
            .find(|(_, job)| job.kind() == kind)
            .map(|(_, job)| job.as_ref())
            .ok_or_else(|| {
                ErrorBody::new(
                    ErrorCode::Invalid,
                    job_kind(&self.job_kinds(), kind).unwrap_err(),
                )
            })
    }

    /// Run one kind of job once, as `worker` (design, section 6.1).
    pub async fn run_job(&self, kind: &str, worker: &str) -> Result<JobRun, ErrorBody> {
        self.nightly_at(kind)?;
        let mut holder = self.pool.acquire().await.map_err(database)?;
        let locked: bool = sqlx::query_scalar(
            "select pg_try_advisory_lock(hashtextextended('ledger-job:' || $1 || ':' || $2, 0))",
        )
        .bind(&self.business)
        .bind(kind)
        .fetch_one(&mut *holder)
        .await
        .map_err(database)?;
        if !locked {
            return Ok(JobRun::Busy);
        }
        let outcome = self.locked_run(&mut holder, kind, worker).await;
        let unlocked = sqlx::query_scalar::<_, bool>(
            "select pg_advisory_unlock(hashtextextended('ledger-job:' || $1 || ':' || $2, 0))",
        )
        .bind(&self.business)
        .bind(kind)
        .fetch_one(&mut *holder)
        .await;
        if !matches!(unlocked, Ok(true)) {
            // the lock must not outlive this run: close the connection rather than give it back to the pool
            holder.detach();
        }
        outcome
    }

    async fn locked_run(
        &self,
        holder: &mut sqlx::pool::PoolConnection<sqlx::Postgres>,
        kind: &str,
        worker: &str,
    ) -> Result<JobRun, ErrorBody> {
        let id: String = {
            let mut tx = holder.begin().await.map_err(database)?;
            self.scope(&mut tx).await?;
            let id = sqlx::query_scalar("select control.job_begin($1, $2)::text")
                .bind(kind)
                .bind(worker)
                .fetch_one(&mut *tx)
                .await
                .map_err(database)?;
            tx.commit().await.map_err(database)?;
            id
        };
        let work = match kind {
            "expire" => self.expire_due().await.map(|count| json!({"count": count})),
            "follow-up" => self
                .follow_up_due()
                .await
                .map(|count| json!({"count": count})),
            "reconcile" => self.reconcile(&id).await,
            "clear-imports" => {
                // two things that don't wait for each other: a file that can't be ended leaves no runs behind, and runs that can't
                // be cleared take nothing from the files' answer
                let files = self.clear_imports().await;
                let (gone, rest) = self.clear_job_runs().await;
                files.map(|mut done| {
                    done["runs_cleared"] = json!(gone);
                    match rest {
                        Ok(false) => {}
                        Ok(true) => done["runs_left"] = json!("the rest goes the next night"),
                        Err(error) => done["runs_error"] = json!(error.message),
                    }
                    done
                })
            }
            "verify" => self.verify_and_record(&id).await,
            _ => match self.module_job(kind) {
                Ok(job) => job.run(self, &id).await,
                Err(error) => Err(error),
            },
        };
        let (status, outcome) = match work {
            Ok(outcome) => ("done", outcome),
            Err(error) => ("failed", json!({"error": error.message})),
        };
        let mut tx = holder.begin().await.map_err(database)?;
        self.scope(&mut tx).await?;
        sqlx::query("select control.job_end($1::uuid, $2, $3)")
            .bind(&id)
            .bind(status)
            .bind(&outcome)
            .execute(&mut *tx)
            .await
            .map_err(database)?;
        tx.commit().await.map_err(database)?;
        Ok(JobRun::Ran {
            id,
            status: status.to_string(),
            outcome,
        })
    }

    /// One pass (M6, the correction of 7 December 2026): each of `kinds` that is due now is run once, in the order of
    /// `job_kinds` whatever the order given, and a kind given twice once. The answer says what each did; a kind that
    /// is not due is not in it. When whether a kind is due cannot be read, the kind is not run and its error says so.
    pub async fn run_due_jobs(
        &self,
        kinds: &[&str],
        worker: &str,
    ) -> Vec<(&'static str, Result<JobRun, ErrorBody>)> {
        let mut pass = Vec::new();
        for kind in self.job_kinds() {
            if !kinds.contains(&kind) {
                continue;
            }
            match self.job_due(kind).await {
                Ok(true) => pass.push((kind, self.run_job(kind, worker).await)),
                Ok(false) => continue,
                Err(mut problem) => {
                    problem.message =
                        format!("whether it is due is not known: {}", problem.message);
                    pass.push((kind, Err(problem)));
                }
            }
        }
        pass
    }

    /// Whether a kind is due now: the kinds of every tick always; a nightly kind once a night after its hour.
    pub async fn job_due(&self, kind: &str) -> Result<bool, ErrorBody> {
        let Some(at) = self.nightly_at(kind)? else {
            return Ok(true);
        };
        let mut tx = self.pool.begin().await.map_err(database)?;
        self.scope(&mut tx).await?;
        let due: bool =
            sqlx::query_scalar("select control.nightly_due($1, $2::time, clock_timestamp())")
                .bind(kind)
                .bind(at)
                .fetch_one(&mut *tx)
                .await
                .map_err(database)?;
        tx.commit().await.map_err(database)?;
        Ok(due)
    }

    /// Reconciliation (design, section 6.2): every balance against its lines, seen at one moment. Nothing differs:
    /// nothing is written. Otherwise `reconcile.report` by the job opens a task for each difference not open already.
    async fn reconcile(&self, run: &str) -> Result<Value, ErrorBody> {
        let mut tx = self.pool.begin().await.map_err(database)?;
        sqlx::query("set transaction isolation level repeatable read, read only")
            .execute(&mut *tx)
            .await
            .map_err(database)?;
        self.scope(&mut tx).await?;
        let differences: Value = sqlx::query_scalar("select kernel.reconcile($1::uuid)")
            .bind(&self.business)
            .fetch_one(&mut *tx)
            .await
            .map_err(database)?;
        tx.commit().await.map_err(database)?;
        let count = differences.as_array().map_or(0, Vec::len);
        if count == 0 {
            return Ok(json!({"count": 0}));
        }
        let reported = self
            .job_command(
                "reconcile.report",
                json!({ "differences": differences }),
                &format!("reconcile:{run}"),
            )
            .await?;
        Ok(json!({"count": count, "opened": reported["opened"]}))
    }

    /// The files nobody finished (M8): each batch without a step for `UNFINISHED_IMPORT_DAYS` is ended by its own command, so
    /// its rows go: cancelled when none of it is applied, closed when some of it is. A batch that can't be ended stops no
    /// other; the run then says so.
    async fn clear_imports(&self) -> Result<Value, ErrorBody> {
        let mut tx = self.pool.begin().await.map_err(database)?;
        self.scope(&mut tx).await?;
        let due: Value = sqlx::query_scalar("select control.unfinished_imports($1)")
            .bind(UNFINISHED_IMPORT_DAYS)
            .fetch_one(&mut *tx)
            .await
            .map_err(database)?;
        tx.commit().await.map_err(database)?;
        let (mut ended, mut failed) = (Vec::new(), Vec::new());
        for one in due.as_array().into_iter().flatten() {
            let (batch, command) = (
                one["batch"].as_str().unwrap_or_default(),
                one["command"].as_str().unwrap_or_default(),
            );
            match self
                .job_command(
                    command,
                    json!({"batch": batch}),
                    &format!("clear-imports:{batch}"),
                )
                .await
            {
                Ok(_) => ended.push(batch.to_string()),
                Err(error) => failed.push(format!("{batch}: {}", error.message)),
            }
        }
        if failed.is_empty() {
            Ok(json!({"count": ended.len(), "ended": ended}))
        } else {
            Err(ErrorBody::new(ErrorCode::Error, failed.join("; ")))
        }
    }

    /// The whole chain, for the night and for whoever asks (`audit.verify`): the events in parts, each a statement of its own, so
    /// that no shop is too big for the statement limit; then the books from their own side. It may be slow, never cut short:
    /// what did not end is an error, not an answer. `took_ms` says how long it was.
    pub(crate) async fn verify_whole(&self) -> Result<Value, ErrorBody> {
        // one at a time: it takes minutes in a big shop, and a client that gave up asks again. Side by side they would take the
        // service's few connections from the tills; whoever waits here holds none
        let _alone = self.verifying.lock().await;
        let began = std::time::Instant::now();
        // part by part, each a statement of its own, up to the last event at the start: the events are immutable, so the
        // parts check the chain one statement would (M6, task 8a)
        let last: i64 = sqlx::query_scalar(
            "select coalesce(max(seq), 0) from kernel.event where business_id = $1::uuid",
        )
        .bind(&self.business)
        .fetch_one(&self.pool)
        .await
        .map_err(database)?;
        let (mut after, mut hash, mut form, mut parts, mut events) =
            (0_i64, None::<Vec<u8>>, 0_i32, 0_i64, 0_i64);
        let mut verified = loop {
            let size = i32::try_from(last - after)
                .unwrap_or(i32::MAX)
                .clamp(1, self.verify_part);
            let mut tx = self.pool.begin().await.map_err(database)?;
            self.scope(&mut tx).await?;
            let part: Value =
                sqlx::query_scalar("select kernel.verify_chain_part($1::uuid, $2, $3, $4, $5)")
                    .bind(&self.business)
                    .bind(after)
                    .bind(hash.as_deref())
                    .bind(form)
                    .bind(size)
                    .fetch_one(&mut *tx)
                    .await
                    .map_err(database)?;
            tx.commit().await.map_err(database)?;
            parts += 1;
            if part["ok"] != true {
                break part;
            }
            events += part["checked"].as_i64().unwrap_or(0);
            after = part["last_seq"].as_i64().unwrap_or(after);
            form = part["form"]
                .as_i64()
                .and_then(|form| form.try_into().ok())
                .unwrap_or(form);
            hash = part["last_hash"].as_str().and_then(hex_bytes);
            if after >= last || part["done"] == true {
                // then the books from their own side: rows that belong to no event, and what no event covers
                let mut tx = self.pool.begin().await.map_err(database)?;
                self.scope(&mut tx).await?;
                // one statement a table can't be cut into parts: it reads only, and may take its time
                sqlx::query("select set_config('statement_timeout', $1, true)")
                    .bind(format!(
                        "{}ms",
                        self.statement_timeout.as_millis().max(1) * 60
                    ))
                    .execute(&mut *tx)
                    .await
                    .map_err(database)?;
                let mut books: Value = sqlx::query_scalar("select kernel.verify_rows($1::uuid)")
                    .bind(&self.business)
                    .fetch_one(&mut *tx)
                    .await
                    .map_err(database)?;
                tx.commit().await.map_err(database)?;
                if books["ok"] == true {
                    books["events"] = json!(events);
                    books["latest_hash"] = part["last_hash"].clone();
                    books["parts"] = json!(parts);
                }
                break books;
            }
        };
        verified["took_ms"] = json!(began.elapsed().as_millis() as u64);
        Ok(verified)
    }

    /// The nightly verification (design, section 6.3): the whole chain, then `audit.checkpoint` by the job.
    async fn verify_and_record(&self, run: &str) -> Result<Value, ErrorBody> {
        let verified = self.verify_whole().await?;
        // the checkpoint records what was verified; how many parts it took is the job's own
        let mut checkpoint = verified.clone();
        if let Some(fields) = checkpoint.as_object_mut() {
            fields.remove("parts");
            fields.remove("took_ms");
        }
        self.job_command("audit.checkpoint", checkpoint, &format!("checkpoint:{run}"))
            .await?;
        Ok(verified)
    }

    /// A command of the job, with its key: its result, or why it was not recorded.
    async fn job_command(
        &self,
        command: &str,
        inputs: Value,
        key: &str,
    ) -> Result<Value, ErrorBody> {
        let request = CommandRequest {
            inputs: inputs.as_object().cloned().unwrap_or_default(),
            reason: Some(format!("the nightly job ({command})")),
            source: None,
            state_token: None,
        };
        let reply = self
            .run_as(
                &Principal::built_in("job"),
                command,
                &request,
                Some(key),
                false,
            )
            .await;
        match reply.result_value() {
            Some(result) if reply.is_ok() => Ok(result.clone()),
            _ => Err(reply.error_body().cloned().unwrap_or_else(|| {
                ErrorBody::new(ErrorCode::Error, format!("{command} gave no answer"))
            })),
        }
    }

    /// The last runs of every kind, newest first (for `tql status`, task 4).
    pub async fn job_runs(&self, most: i32) -> Result<Value, ErrorBody> {
        let mut tx = self.pool.begin().await.map_err(database)?;
        self.scope(&mut tx).await?;
        let runs: Value = sqlx::query_scalar("select control.job_runs($1)")
            .bind(most)
            .fetch_one(&mut *tx)
            .await
            .map_err(database)?;
        tx.commit().await.map_err(database)?;
        Ok(runs)
    }

    /// Each kind this gate runs with its last run, or `never`; one that nobody runs any more is `cut off`, a night that went by
    /// without its run is `missed` (M8).
    pub async fn last_job_runs(&self) -> Result<Value, ErrorBody> {
        let mut tx = self.pool.begin().await.map_err(database)?;
        self.scope(&mut tx).await?;
        let kinds = self
            .job_kinds()
            .into_iter()
            .map(|kind| -> Result<Value, ErrorBody> {
                Ok(json!({"kind": kind, "at": self.nightly_at(kind)?}))
            })
            .collect::<Result<Vec<_>, _>>()?;
        let runs: Value = sqlx::query_scalar("select control.last_job_runs($1)")
            .bind(Value::Array(kinds))
            .fetch_one(&mut *tx)
            .await
            .map_err(database)?;
        tx.commit().await.map_err(database)?;
        Ok(runs)
    }

    /// The old runs of the kinds of every tick: those that did nothing, and those that failed, each after its days (M8). Part by
    /// part, until none is left or the time is over. How many went, and whether some are left; an error keeps what went before it.
    async fn clear_job_runs(&self) -> (i64, Result<bool, ErrorBody>) {
        let ticking: Vec<&str> = self
            .job_kinds()
            .into_iter()
            .filter(|kind| matches!(self.nightly_at(kind), Ok(None)))
            .collect();
        let (most, time) = self.clear_part;
        let (began, mut gone) = (std::time::Instant::now(), 0);
        loop {
            match self.clear_runs_part(&ticking, most).await {
                Ok(part) => {
                    gone += part;
                    if part < i64::from(most) {
                        return (gone, Ok(false));
                    }
                    if began.elapsed() >= time {
                        return (gone, Ok(true));
                    }
                }
                Err(error) => return (gone, Err(error)),
            }
        }
    }

    async fn clear_runs_part(&self, kinds: &[&str], most: i32) -> Result<i64, ErrorBody> {
        let mut tx = self.pool.begin().await.map_err(database)?;
        self.scope(&mut tx).await?;
        let gone = sqlx::query_scalar("select control.clear_job_runs($1, $2, $3, $4)")
            .bind(EMPTY_RUN_DAYS)
            .bind(FAILED_RUN_DAYS)
            .bind(kinds)
            .bind(most)
            .fetch_one(&mut *tx)
            .await
            .map_err(database)?;
        tx.commit().await.map_err(database)?;
        Ok(gone)
    }

    /// The business and the time limits of a job's own transaction.
    pub(crate) async fn scope(&self, tx: &mut sqlx::PgConnection) -> Result<(), ErrorBody> {
        let idle = format!("{}ms", self.statement_timeout.as_millis().max(1) * 10);
        sqlx::query(
            "select set_config('ledger.business_id', $1, true), set_config('ledger.scope', 'all', true), \
                    set_config('statement_timeout', $2, true), set_config('idle_in_transaction_session_timeout', $3, true)",
        )
        .bind(&self.business)
        .bind(self.limit())
        .bind(idle)
        .execute(&mut *tx)
        .await
        .map_err(database)?;
        Ok(())
    }
}

/// The bytes a hexadecimal text names, or `None` when it names none.
fn hex_bytes(text: &str) -> Option<Vec<u8>> {
    if !text.len().is_multiple_of(2) {
        return None;
    }
    (0..text.len())
        .step_by(2)
        .map(|at| u8::from_str_radix(text.get(at..at + 2)?, 16).ok())
        .collect()
}
