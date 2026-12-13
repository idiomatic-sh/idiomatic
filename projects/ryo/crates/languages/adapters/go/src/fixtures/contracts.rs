//! The contracts of the language over its own ports, for this crate's unit tests.

use crate::fixtures::contract::QuietKit;
use crate::inbound::use_cases::project::use_case::ProjectPorts;

/// The `walk` use case over the language's real syntax and notes adapters.
#[must_use = "builds the concrete Go walk for crate unit tests"]
pub(crate) fn walk() -> impl ryo_language::walk::interface::WalkUseCase<Instruments = QuietKit> {
    crate::build_walk(QuietKit)
}

/// The `project` use case over the language's real outbound adapters.
#[must_use = "builds the concrete Go project reader for crate unit tests"]
pub(crate) fn project() -> crate::GoProject<impl ProjectPorts, QuietKit> {
    crate::build_project(QuietKit)
}

/// Compose the same file readers used by registration and linking.
pub(crate) fn readers()
-> crate::BoundReaders<QuietKit, crate::domain::literals::service::LiteralsService<QuietKit>> {
    crate::build_readers(
        QuietKit,
        crate::domain::literals::service::LiteralsService::new(QuietKit),
    )
}
