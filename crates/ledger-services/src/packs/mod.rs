//! Packs (P1-01; design `m7-shared-services.md`, section 3 and "Task 1 in detail"; decision 0012). A pack brings a
//! domain, a country or a trade to a business as data: one TOML file, the manifest. This module reads a manifest and
//! plans its install, without the database: the steps are ordinary commands, each with its inputs and its key. The
//! installer (`installer.rs`, task 2) runs them through the gate, and knows nothing else of the database.

mod installer;
mod manifest;
mod plan;
mod rights;

pub(crate) use installer::beside;
pub use installer::{Outcome, install, installed, remove, upgrade};
pub(crate) use manifest::digest;
pub use manifest::{Fault, Header, Kind, Manifest, Requirement, Section, Version};
pub use plan::{Installed, InstalledObject, InstalledPack, Laid, Plan, Step};
pub use rights::Wider;
