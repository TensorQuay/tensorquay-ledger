//! Deciding held commands (group `approval`; milestone M4, task 5): approve, reject, and the read of a request. The
//! pipeline routes a decision to `Gate::decide`, which checks the approver and, for an approval, runs the held command
//! again as its proposer on the state as it is now.

use super::*;

/// The group a permission may name instead of each command.
const GROUP: &str = "approval";

/// What a decision does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Decision {
    Approve,
    Reject,
}

/// `approval.approve` and `approval.reject`.
pub(super) struct Decide {
    info: fn() -> CommandInfo,
    decision: Decision,
}

pub(super) fn approval_approve() -> Decide {
    Decide {
        info: info_approval_approve,
        decision: Decision::Approve,
    }
}

pub(super) fn approval_reject() -> Decide {
    Decide {
        info: info_approval_reject,
        decision: Decision::Reject,
    }
}

impl Handler for Decide {
    fn info(&self) -> CommandInfo {
        (self.info)()
    }

    fn group(&self) -> &'static str {
        GROUP
    }

    fn decision(&self) -> Option<Decision> {
        Some(self.decision)
    }

    fn execute<'a>(&'a self, _step: Step<'a>, _inputs: &'a Value) -> Boxed<'a, Done> {
        // never reached: the pipeline gives a decision to Gate::decide
        Box::pin(async move {
            Err(ErrorBody::new(
                ledger_api::ErrorCode::Error,
                "a decision is made by the gate's decide",
            ))
        })
    }
}

/// `approval.expire`: the job worker closes a pending request past its time (M4, task 6). Before its time, or once
/// decided, the database refuses it.
pub(super) fn approval_expire() -> Call {
    Call::new(
        info_approval_expire,
        GROUP,
        "select control.expire_request($1)",
    )
}

/// `approval.get`: for those who hold the approval right, and for whoever made the request (GAT-029).
pub(super) struct GetRequest;

/// The number of the request a read names.
fn number(inputs: &Map<String, Value>) -> &str {
    inputs
        .get("request")
        .and_then(Value::as_str)
        .unwrap_or_default()
}

impl ReadHandler for GetRequest {
    fn info(&self) -> CommandInfo {
        info_approval_get()
    }

    fn group(&self) -> &'static str {
        GROUP
    }

    fn has_own(&self) -> bool {
        true
    }

    fn own<'a>(
        &'a self,
        gate: &'a Gate,
        principal: &'a Principal,
        inputs: &'a Map<String, Value>,
    ) -> Boxed<'a, bool> {
        Box::pin(gate.made_request(principal, number(inputs)))
    }

    /// The request, if it is theirs to find: another's answers as a number that does not exist.
    fn run<'a>(
        &'a self,
        gate: &'a Gate,
        principal: &'a Principal,
        inputs: &'a Map<String, Value>,
    ) -> Boxed<'a, Value> {
        Box::pin(async move {
            let number = number(inputs);
            if !gate.finds(principal, "approval.get", number).await? {
                return Err(crate::no_request(number));
            }
            let request = gate.request(number.to_string()).await?;
            let request = gate.with_its_day(request).await?;
            let mut said = gate.request_said(principal, request).await?;
            // `rules` stays the codes, as programs read it; what each says is told beside it (M8)
            said["held_by"] = gate.rules_told(&said["rules"]).await;
            crate::alike::tell(&gate.like_ones_of(principal, number).await?, &mut said);
            Ok(said)
        })
    }
}

/// `approval.list` (M8): what waits, and for whom. Whoever is signed in may ask: they are shown what `approval.get` answers them,
/// and somebody without any right their own requests.
pub(super) struct ListRequests;

impl ReadHandler for ListRequests {
    fn info(&self) -> CommandInfo {
        info_approval_list()
    }

    fn group(&self) -> &'static str {
        GROUP
    }

    fn has_own(&self) -> bool {
        true
    }

    fn own<'a>(
        &'a self,
        _gate: &'a Gate,
        _principal: &'a Principal,
        _inputs: &'a Map<String, Value>,
    ) -> Boxed<'a, bool> {
        Box::pin(async { Ok(true) })
    }

    fn run<'a>(
        &'a self,
        gate: &'a Gate,
        principal: &'a Principal,
        inputs: &'a Map<String, Value>,
    ) -> Boxed<'a, Value> {
        Box::pin(gate.requests_listed(principal, inputs))
    }
}

fn info_approval_list() -> CommandInfo {
    CommandInfo {
        name: "approval.list".into(),
        summary: "What waits for approval, the first to expire on top; yours: you may decide it. What is asked is in approval.get".into(),
        inputs: vec![
            text(
                "status",
                false,
                "pending (when not given), committed, refused, rejected or expired",
            ),
            InputSpec::new(
                "limit",
                InputKind::Integer,
                false,
                "At most this many, 1 to 100; 50 when not given",
            ),
            text(
                "cursor",
                false,
                "Where the last page ended: its next_cursor, as it came",
            ),
        ],
    }
}

fn info_approval_approve() -> CommandInfo {
    CommandInfo {
        name: "approval.approve".into(),
        summary: "Approve a held command: it runs again as its proposer, on the state as it is now"
            .into(),
        inputs: vec![code(
            "request",
            true,
            "The request's number, such as APR-000001",
        )],
    }
}

fn info_approval_reject() -> CommandInfo {
    CommandInfo {
        name: "approval.reject".into(),
        summary: "Reject a held command; it is never run".into(),
        inputs: vec![
            code("request", true, "The request's number, such as APR-000001"),
            text("reason", false, "Why"),
        ],
    }
}

fn info_approval_expire() -> CommandInfo {
    CommandInfo {
        name: "approval.expire".into(),
        summary: "Close a request past its time as expired; the job worker runs it".into(),
        inputs: vec![code("request", true, "The request's number")],
    }
}

fn info_approval_get() -> CommandInfo {
    CommandInfo {
        name: "approval.get".into(),
        summary: "A request for approval: what it asks, who proposed it, its rule, who may decide, its status and the event that decided it; whoever made the request may read it, and the person their agent made it for".into(),
        inputs: vec![code("request", true, "The request's number")],
    }
}
