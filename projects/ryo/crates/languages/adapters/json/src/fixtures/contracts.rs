//! The contracts of the JSON language over its own ports, for this crate's unit tests.

use crate::fixtures::contract::QuietKit;
use crate::inbound::use_cases::project::use_case::ProjectContract;
use crate::outbound::syntax::interface::SyntaxPort;

/// The `walk` use case over JSON's real `jsonc_parser` syntax adapter.
#[must_use = "builds the concrete JSON walk for crate unit tests"]
pub(crate) fn walk() -> crate::ProviderWalk<
    impl SyntaxPort<QuietKit>,
    QuietKit,
    ryo_language::DecodedService,
    crate::SyntaxService<QuietKit>,
> {
    crate::build_walk(QuietKit)
}

/// The `project` use case for JSON.
#[must_use = "builds the concrete JSON project reader for crate unit tests"]
pub(crate) fn project() -> ProjectContract<QuietKit, ryo_language::FilesService<QuietKit>> {
    crate::build_project(QuietKit)
}
