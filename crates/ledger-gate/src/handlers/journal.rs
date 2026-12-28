//! The commands of journals (group `journal`): post a balanced entry or a hold, resolve a hold, move a document,
//! reverse an event (milestones M1 and M2).

use super::*;

/// The group a permission may name instead of each command.
const GROUP: &str = "journal";

/// `journal.post`: one balanced entry, or a hold with `pending`; the reply shows the balances it touched.
pub(super) struct PostJournal;

impl Handler for PostJournal {
    fn info(&self) -> CommandInfo {
        info_journal_post()
    }

    fn dates(&self) -> Option<Dates> {
        Some(Dates::Entry)
    }

    fn moves(&self) -> Moves {
        Moves::Lines
    }

    /// The example's kind is quantity: at least two lines, each with what it moves.
    fn shown_too(&self) -> &'static [&'static str] {
        &["lines", "lines.sku", "lines.quantity"]
    }

    fn group(&self) -> &'static str {
        GROUP
    }

    /// Every balance a line moves: of its account, in its variant or currency, of its party.
    fn reads(&self, inputs: &Value) -> ReadSet {
        let mut reads = ReadSet::default();
        for line in inputs["lines"].as_array().into_iter().flatten() {
            if let Some(account) = line["account"].as_str() {
                reads.balance(
                    account,
                    line["sku"].as_str(),
                    line["currency"].as_str(),
                    line["party"].as_str(),
                );
            }
        }
        reads
    }

    fn execute<'a>(&'a self, step: Step<'a>, inputs: &'a Value) -> Boxed<'a, Done> {
        Box::pin(async move {
            let posted =
                kernel_call(step.tx, "select kernel.post_entry($1)", inputs.clone()).await?;
            // the balances its lines touched, as the kernel found them under their locks (M6, task 8a)
            let mut result = json!({"entry_id": posted["entry_id"], "document": posted["document"], "unit": posted["unit"], "balances": posted["balances"]});
            // a hold is named by the key of the command that placed it
            if inputs["pending"] == json!(true) {
                result["hold"] = json!(step.key);
            }
            Ok(Done::of(result))
        })
    }

    fn lands_first<'a>(&'a self, step: Step<'a>, inputs: &'a Value) -> Boxed<'a, Vec<String>> {
        let accounts = inputs["lines"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|line| line["account"].as_str())
            .collect();
        Box::pin(entry_lands(step, inputs["unit"].as_str(), accounts))
    }
}

/// `hold.post` and `hold.void`: a hold resolved, one way or the other.
pub(super) struct ResolveHold {
    info: fn() -> CommandInfo,
    action: &'static str,
}

pub(super) fn hold_post() -> ResolveHold {
    ResolveHold {
        info: info_hold_post,
        action: "post",
    }
}

pub(super) fn hold_void() -> ResolveHold {
    ResolveHold {
        info: info_hold_void,
        action: "void",
    }
}

impl Handler for ResolveHold {
    fn info(&self) -> CommandInfo {
        (self.info)()
    }

    fn group(&self) -> &'static str {
        GROUP
    }

    fn dates(&self) -> Option<Dates> {
        (self.action == "post").then_some(Dates::Entry)
    }

    /// A hold posted moves what it held; one voided moves nothing.
    fn moves(&self) -> Moves {
        if self.action == "post" {
            Moves::Written
        } else {
            Moves::Nothing
        }
    }

    fn execute<'a>(&'a self, step: Step<'a>, inputs: &'a Value) -> Boxed<'a, Done> {
        Box::pin(async move {
            let mut resolution = inputs.clone();
            resolution["action"] = json!(self.action);
            kernel_call(step.tx, "select kernel.resolve_hold($1)", resolution)
                .await
                .map(Done::of)
        })
    }
}

pub(super) fn document_move() -> Call {
    Call::new(
        info_document_move,
        GROUP,
        "select kernel.set_document_status($1::jsonb ->> 'number', $1::jsonb ->> 'to')",
    )
    .reading(|inputs| {
        let mut reads = ReadSet::default();
        if let Some(number) = inputs["number"].as_str() {
            reads.document(number);
        }
        reads
    })
}

pub(super) fn event_reverse() -> Call {
    Call::new(info_event_reverse, GROUP, "select kernel.undo($1)")
        .moving(Moves::Written)
        .dating(Dates::Entry)
        .knowing((UNDOES_TRADE, undoes_trade))
        .costing(&["put_right.cost_minor"])
}

/// What a reversal undoes, when it is more than a journal: a sale, goods received, moved or counted (M8). Their papers have
/// commands of their own with rules of their own, and `event.reverse` would go round them all.
const UNDOES_TRADE: Fact = Fact {
    name: "undoes_trade",
    is: "1 where what is undone was made by another command than a journal's: a sale, goods received or counted; else 0",
    says: "it undoes a paper of trade, not a journal",
    warns: None,
    class: None,
};

/// By the commands that wrote what is named: the event of that key and the paper of that number, as `kernel.undo` takes either.
/// All of them must be a journal's. One this version doesn't know, or can't read, counts as trade: a person looks.
fn undoes_trade<'a>(step: Step<'a>, inputs: &'a Value) -> Boxed<'a, Value> {
    Box::pin(async move {
        let commands: Vec<String> = sqlx::query_scalar(
            "select v.command from kernel.event v where v.business_id = $1::uuid and v.idempotency_key = $2 \
             union all \
             select v.command from kernel.document d \
               join kernel.event v on v.business_id = d.business_id and v.id = d.created_event_id \
              where d.business_id = $1::uuid and d.number = upper(btrim($2))",
        )
        .bind(step.business)
        .bind(inputs["event"].as_str())
        .fetch_all(&mut **step.tx)
        .await
        .map_err(database)?;
        let journal = !commands.is_empty()
            && commands
                .iter()
                .all(|command| step.modules.catalogue().group(command) == GROUP);
        Ok(json!({UNDOES_TRADE.name: if journal { "0" } else { "1" }}))
    })
}

fn info_journal_post() -> CommandInfo {
    CommandInfo {
        name: "journal.post".into(),
        summary: "Post an entry that balances for each item and in each currency".into(),
        inputs: vec![
            InputSpec::new(
                "pending",
                InputKind::Flag,
                false,
                "A hold: what it takes is reserved, nothing is posted",
            ),
            InputSpec::new(
                "expires_at",
                InputKind::Time,
                false,
                "For a hold: when the job worker voids it",
            ),
            InputSpec::new("kind", InputKind::Choice, true, "What the entry moves")
                .choices(&["quantity", "money"]),
            InputSpec::new(
                "effective_at",
                InputKind::Time,
                false,
                "When it takes effect",
            ),
            InputSpec::new("lines", InputKind::Records, true, "The lines, at least two").fields(
                vec![
                    code("account", true, "The account"),
                    code("sku", false, "For a quantity: the variant"),
                    InputSpec::new(
                        "quantity",
                        InputKind::Decimal,
                        false,
                        "For a quantity: signed, up to four places",
                    ),
                    InputSpec::new(
                        "amount_minor",
                        InputKind::Integer,
                        false,
                        "For money: signed, in the smallest unit",
                    ),
                    code("currency", false, "For money: the currency"),
                    code(
                        "party",
                        false,
                        "The party it is kept under: who owes, whose leave",
                    ),
                    code(
                        "unit",
                        false,
                        "The line's unit: always its document's; named only to be checked",
                    ),
                    InputSpec::new(
                        "dims",
                        InputKind::Pairs,
                        false,
                        "One value for each dimension, such as channel shop",
                    ),
                ],
            ),
            code(
                "unit",
                false,
                "The document's unit; when not given, the nearest unit holding every location it touches",
            ),
        ],
    }
}

fn info_hold_post() -> CommandInfo {
    CommandInfo {
        name: "hold.post".into(),
        summary: "Post a hold: all of it, or that much of each line; the rest is released".into(),
        inputs: vec![
            text("hold", true, "The key of the command that placed the hold"),
            InputSpec::new(
                "quantity",
                InputKind::Decimal,
                false,
                "For a quantity hold: how much of each line",
            ),
            InputSpec::new(
                "amount_minor",
                InputKind::Integer,
                false,
                "For a money hold: how much of each line",
            ),
            InputSpec::new(
                "effective_at",
                InputKind::Time,
                false,
                "When the posted entry takes effect: now unless given",
            ),
        ],
    }
}

fn info_hold_void() -> CommandInfo {
    CommandInfo {
        name: "hold.void".into(),
        summary: "Void a hold: all of it is released, nothing is posted".into(),
        inputs: vec![text(
            "hold",
            true,
            "The key of the command that placed the hold",
        )],
    }
}

fn info_document_move() -> CommandInfo {
    CommandInfo {
        name: "document.move".into(),
        summary: "Move a document's status, if its workflow lists the move".into(),
        inputs: vec![
            code("number", true, "The document's number, such as J-000001"),
            code("to", true, "The status to move it to"),
        ],
    }
}

fn info_event_reverse() -> CommandInfo {
    CommandInfo {
        name: "event.reverse".into(),
        summary:
            "Reverse a posted journal by a new event: every line negated, the first event kept"
                .into(),
        inputs: vec![
            text(
                "event",
                true,
                "What to undo: the number of its paper, such as S-000003, or the key of the command that posted it",
            ),
            InputSpec::new(
                "effective_at",
                InputKind::Time,
                false,
                "When the reversal takes effect: now unless given. Last month's figures keep what is undone today",
            ),
        ],
    }
}

#[cfg(test)]
mod tests {
    use crate::handlers::Handler;

    /// What was put right by an undoing is what goods cost: the gate leaves the figure out for who may not read costs.
    #[test]
    fn an_undoing_tells_a_cost_as_one() {
        let parts = super::event_reverse().classed();
        assert_eq!(parts.len(), 1);
        assert_eq!(
            (parts[0].class, parts[0].path),
            (crate::classed::COST, "put_right.cost_minor")
        );
    }
}
