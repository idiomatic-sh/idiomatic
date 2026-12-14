//! The contracts of the language over its own ports, for this crate's unit tests.

use crate::domain::file_view::types::GoWalk;
use crate::fixtures::contract::QuietKit;
use crate::inbound::use_cases::project::use_case::{ProjectContract, ProjectPorts};
use crate::inbound::use_cases::walk::use_case::WalkPorts;
use crate::outbound::notes::interface::NotesPort;
use crate::outbound::syntax::interface::SyntaxPort;

/// The `walk` use case over the language's real syntax and notes adapters.
#[must_use = "builds the concrete Go walk for crate unit tests"]
pub(crate) fn walk() -> GoWalk<WalkPorts<impl SyntaxPort, impl NotesPort, QuietKit>> {
    crate::build_walk(QuietKit)
}

/// The `project` use case over the language's real outbound adapters.
#[must_use = "builds the concrete Go project reader for crate unit tests"]
pub(crate) fn project()
-> ProjectContract<impl ProjectPorts, QuietKit, impl ryo_language::Files + Send + Sync> {
    crate::build_project(QuietKit)
}
