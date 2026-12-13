//! Test instances of the production language contracts.

use crate::domain::file_view::types::RustWalk;
use crate::fixtures::contract::QuietKit;
use crate::inbound::use_cases::project::use_case::{ProjectPorts as _, RustManifests};
use crate::outbound::notes::interface::NotesPort;
use crate::outbound::syntax::interface::SyntaxPort;
use ryo_language::Instruments;

/// The `walk` use case over the language's real syntax and notes adapters.
#[must_use = "builds the concrete Rust walk for crate unit tests"]
pub(crate) fn walk() -> RustWalk<crate::RustWalkPorts<impl SyntaxPort, impl NotesPort, QuietKit>> {
    walk_with(QuietKit)
}

/// The production walk with a kit supplied by the unit test.
#[must_use = "builds the Rust walk with the caller's instruments"]
pub(crate) fn walk_with<I>(
    instruments: I,
) -> RustWalk<crate::RustWalkPorts<impl SyntaxPort, impl NotesPort, I>>
where
    I: Instruments,
{
    crate::build_walk(instruments)
}

/// The `project` use case over the language's real outbound adapters.
#[must_use = "builds the concrete Rust project reader for crate unit tests"]
pub(crate) fn project() -> impl ryo_language::ProjectEngine {
    let project = crate::build_project(QuietKit);
    let readers = project.env.readers().clone();
    ryo_language::LinkedProject::<_, _, RustManifests>::with_readers(project, QuietKit, readers)
}

/// Bind a syntax reader through the production assembly for scripted trees.
pub(crate) fn reader() -> crate::RustReader<QuietKit, ryo_language::ElementReadsService> {
    crate::rust_reader(ryo_language::ElementReadsService, QuietKit)
}
