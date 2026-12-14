//! The contracts of the language over its own ports, for this provider's own unit tests.

use super::contract::QuietKit;
use crate::domain::model_view::types::ProviderWalk;
use crate::inbound::use_cases::walk::use_case::WalkPorts;
use crate::outbound::brace_format::interface::BraceFormatPort;
use crate::outbound::format_syntax::interface::FormatSyntaxPort;
use crate::outbound::literal_expression::interface::LiteralExpressionPort;
use crate::outbound::notes::interface::NotesPort;
use crate::outbound::syntax::interface::SyntaxOutboundPort;
use crate::settings::Settings;
use ryo_language::project::interface::ProjectUseCase;

/// Use the production factory with quiet instruments for policy and reader checks.
pub(crate) fn linked()
-> Result<ryo_language::LanguageConnection<QuietKit>, ryo_language::FixedNamesError> {
    linked_with(QuietKit, QuietKit)
}

/// Link the production worker and dictionary with independently chosen instruments.
fn linked_with<I>(
    worker: I,
    storage: I,
) -> Result<ryo_language::LanguageConnection<I>, ryo_language::FixedNamesError>
where
    I: ryo_language::Instruments,
{
    let dependencies = ryo_language::author::concepts::files::factory::new(worker.clone());
    let dictionaries = ryo_language::DictionaryFactory::new(storage);
    crate::factory::new(
        worker,
        dependencies,
        dictionaries,
        &mut ryo_language::OrdinaryRegistration(ryo_language::SymbolTableService),
        Settings::default(),
    )
}

/// Builds the concrete `WalkProviderServicePort` over Python's default parser settings and quiet instruments.
#[must_use = "caller walks Python files through this use case"]
pub(crate) fn walk() -> ProviderWalk<
    WalkPorts<
        impl SyntaxOutboundPort<QuietKit>,
        impl NotesPort,
        QuietKit,
        impl BraceFormatPort,
        impl FormatSyntaxPort,
        impl LiteralExpressionPort,
        impl ryo_language::walk::interface::LanguageServicePort + Send + Sync + 'static,
        impl crate::domain::fact_notes::interface::FactNotesServicePort,
        impl crate::types::RelationReaders<QuietKit>,
    >,
> {
    crate::factory::build_worker(
        QuietKit,
        crate::domain::language::factory::new(QuietKit),
        crate::domain::node::service::NodeService,
        Settings::default(),
    )
}

/// Recognize only a caller-selected path.
struct SelectedFile;

impl ryo_language::walk::interface::LanguageServicePort for SelectedFile {
    fn recognizes(&self, path: ryo_language::SourcePath<'_>) -> ryo_language::Recognition {
        if path.as_ref() == "selected.probe" {
            ryo_language::Recognition::Reads
        } else {
            ryo_language::Recognition::Declines
        }
    }
}

/// Keep the production worker graph while substituting its recognition policy.
pub(crate) fn selected_walk() -> impl ryo_language::walk::interface::WalkProviderServicePort {
    crate::factory::build_worker(
        QuietKit,
        SelectedFile,
        crate::domain::node::service::NodeService,
        Settings::default(),
    )
}

/// Builds the concrete `ProjectUseCase` with all five Python manifest adapters.
#[must_use = "caller resolves Python project manifests through this use case"]
pub(crate) fn project() -> impl ProjectUseCase<Derived = crate::domain::links::types::Linked> {
    crate::factory::build_project(
        QuietKit,
        ryo_language::author::concepts::files::factory::new(QuietKit),
    )
}

/// Bind the worker separately from tree and dictionary storage.
pub(crate) fn probe<I>(
    worker: I,
    storage: I,
) -> super::contract::RelationProbe<I>
where
    I: ryo_language::Instruments,
{
    super::contract::RelationProbe::new(
        linked_with(worker, storage.clone()).expect("link python"),
        ryo_language::FileTreeFactory::new(storage),
    )
}
