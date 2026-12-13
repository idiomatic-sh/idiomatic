//! The contracts of the language over its own ports, for this crate's unit tests.

use crate::domain::file_view::types::MarkdownWalk;
use crate::fixtures::contract::QuietKit;
use crate::inbound::use_cases::project::use_case::ProjectContract;
use crate::inbound::use_cases::walk::use_case::WalkPorts;
use crate::outbound::syntax::interface::SyntaxPort;

/// The `walk` use case over the language's real `pulldown_cmark` adapter.
#[must_use = "builds the concrete Markdown walk for crate unit tests"]
pub(crate) fn walk() -> MarkdownWalk<
    WalkPorts<impl SyntaxPort<QuietKit>, QuietKit>,
    QuietKit,
    crate::ProviderFills<QuietKit>,
> {
    crate::build_walk(QuietKit)
}

/// The `project` use case for crate unit tests.
#[must_use = "builds the concrete Markdown project reader for crate unit tests"]
pub(crate) fn project() -> ProjectContract<QuietKit, ryo_language::FilesService<QuietKit>> {
    crate::build_project(QuietKit)
}
