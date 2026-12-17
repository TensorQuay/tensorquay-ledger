//! The shared services of TensorQuay Ledger (ring 2; `docs/design/DEPENDENCIES.md`, section 4): what every industry
//! needs before any module. Each service is a module here behind a small interface; `ledgerd` wires them.

pub mod exports;
pub mod imports;
pub mod packs;
pub mod profiles;
pub mod setup;

use ledger_api::{CommandRequest, Reply};
use ledger_gate::{Gate, Principal};

/// A command as `ledgerd` runs it for a caller: one of the gate's, or one whose steps a service here runs in order
/// (M7, task 6b). A new command of several steps is one more line here; the gate and `ledgerd` do not change.
pub async fn run_as(
    gate: &Gate,
    principal: &Principal,
    command: &str,
    request: &CommandRequest,
    key: Option<&str>,
    dry_run: bool,
) -> Reply {
    match command {
        "import.map" => imports::map(gate, principal, request, key, dry_run).await,
        "import.preview" => imports::preview(gate, principal, request, key, dry_run).await,
        "import.apply" => imports::apply(gate, principal, request, key, dry_run).await,
        "profile.apply" => profiles::apply(gate, principal, request, key, dry_run).await,
        _ => gate.run_as(principal, command, request, key, dry_run).await,
    }
}

/// A read as `ledgerd` runs it for a caller: a file read made here from the rows the gate gives the caller (M7, task 8);
/// any other read, the gate's. A new file read is one more line here; the gate and `ledgerd` do not change.
pub async fn read_as(
    gate: &Gate,
    principal: &Principal,
    read: &str,
    inputs: &serde_json::Map<String, serde_json::Value>,
) -> Reply {
    match read {
        "export.entries" => exports::entries(gate, principal, inputs).await,
        "export.records" => exports::records(gate, principal, inputs).await,
        "document.render" => exports::document(gate, principal, inputs).await,
        "report.render" => exports::report(gate, principal, inputs).await,
        _ => gate.read_as(principal, read, inputs).await,
    }
}
