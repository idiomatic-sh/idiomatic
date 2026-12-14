//! The contracts of the JSON language over its own ports, for this crate's unit tests.

use crate::domain::file_view::types::JsonWalk;
use crate::fixtures::contract::QuietKit;
use crate::inbound::use_cases::project::use_case::ProjectContract;
use crate::inbound::use_cases::walk::use_case::WalkPorts;
use crate::outbound::syntax::interface::SyntaxPort;

/// The `walk` use case over JSON's real `jsonc_parser` syntax adapter.
#[must_use = "builds the concrete JSON walk for crate unit tests"]
pub(crate) fn walk() -> JsonWalk<WalkPorts<impl SyntaxPort<QuietKit>, QuietKit>, QuietKit> {
    crate::build_walk(QuietKit)
}

/// The `project` use case for JSON.
#[must_use = "builds the concrete JSON project reader for crate unit tests"]
pub(crate) fn project() -> ProjectContract<QuietKit, impl ryo_language::Files + Send + Sync> {
    ProjectContract::new(
        QuietKit,
        ryo_language::author::concepts::files::factory::new(QuietKit),
    )
}

/// Real JSON parser with the fixture kit bound to its source reader.
pub(crate) fn syntax() -> impl SyntaxPort<QuietKit> {
    walk().ports.syntax
}
