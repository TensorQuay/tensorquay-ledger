//! The commands of privacy (group `privacy`): a person erased (milestone M2, task 8).

use super::*;

/// The group a permission may name instead of each command.
const GROUP: &str = "privacy";

pub(super) fn party_redact() -> Call {
    Call::new(
        info_party_redact,
        GROUP,
        "select kernel.redact_party($1::jsonb ->> 'code')",
    )
    .checked(reason_given)
    .with_a_reason()
}

/// Erasing a person needs a reason: who asked, and why.
fn reason_given(request: &CommandRequest) -> Result<(), String> {
    if request
        .reason
        .as_deref()
        .is_none_or(|reason| reason.trim().is_empty())
    {
        return Err(
            "party.redact needs a reason: who asked to erase the person, and why".to_string(),
        );
    }
    Ok(())
}

fn info_party_redact() -> CommandInfo {
    CommandInfo {
        name: "party.redact".into(),
        summary:
            "Erase a person: blank the name, phone and email in every version. Give the reason"
                .into(),
        inputs: vec![code("code", true, "The party's code")],
    }
}
