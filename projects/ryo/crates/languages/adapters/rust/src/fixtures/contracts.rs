//! Test instances of the production language contracts.

use crate::domain::file_view::types::RustWalk;
use crate::fixtures::contract::QuietKit;
use crate::inbound::use_cases::project::use_case::{ProjectContract, ProjectPorts};
use crate::outbound::notes::interface::NotesPort;
use crate::outbound::syntax::interface::SyntaxOutboundPort;
use ryo_language::Instruments;

/// Use the production factory with quiet instruments for policy and reader checks.
pub(crate) fn linked()
-> Result<ryo_language::LanguageConnection<QuietKit>, ryo_language::FixedNamesError> {
    let kit = QuietKit;
    let dependencies = ryo_language::author::concepts::files::factory::new(kit);
    let dictionaries = ryo_language::DictionaryFactory::new(kit);
    crate::factory::new(
        kit,
        dependencies,
        dictionaries,
        &mut ryo_language::OrdinaryRegistration(ryo_language::SymbolTableService),
    )
}

/// The `walk` use case over the language's real syntax and notes adapters.
#[must_use = "builds the concrete Rust walk for crate unit tests"]
pub(crate) fn walk() -> RustWalk<
    crate::factory::RustWalkPorts<
        impl SyntaxOutboundPort,
        impl NotesPort,
        QuietKit,
        impl ryo_language::walk::interface::LanguageServicePort,
        impl crate::domain::file_view::interface::FileViewServicePort + Send + Sync,
        impl crate::domain::mention::interface::MentionServicePort + Send + Sync,
        impl crate::domain::file_view::interface::RelationReadersServicePort<QuietKit> + Send + Sync,
    >,
> {
    walk_with(QuietKit)
}

/// The production walk with a kit supplied by the unit test.
#[must_use = "builds the Rust walk with the caller's instruments"]
pub(crate) fn walk_with<I>(
    instruments: I,
) -> RustWalk<
    crate::factory::RustWalkPorts<
        impl SyntaxOutboundPort,
        impl NotesPort,
        I,
        impl ryo_language::walk::interface::LanguageServicePort,
        impl crate::domain::file_view::interface::FileViewServicePort + Send + Sync,
        impl crate::domain::mention::interface::MentionServicePort + Send + Sync,
        impl crate::domain::file_view::interface::RelationReadersServicePort<I> + Send + Sync,
    >,
>
where
    I: Instruments,
{
    crate::factory::build_worker(
        instruments.clone(),
        crate::domain::language::factory::new(instruments.clone()),
        crate::factory::file_view(instruments, ryo_language::ElementReadsService),
        ryo_language::ElementReadsService,
        ryo_language::CellsService,
        crate::domain::scopes::service::ScopesService,
    )
}

/// The `project` use case over the language's real outbound adapters.
#[must_use = "builds the concrete Rust project reader for crate unit tests"]
pub(crate) fn project()
-> ProjectContract<impl ProjectPorts, impl crate::domain::link_state::interface::LinkState> {
    crate::factory::build_project(
        QuietKit,
        ryo_language::author::concepts::files::factory::new(QuietKit),
    )
}
