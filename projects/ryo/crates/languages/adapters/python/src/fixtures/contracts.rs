//! The contracts of the language over its own ports, for this provider's own unit tests.

use super::contract::QuietKit;
use crate::inbound::use_cases::walk::use_case::{WalkPorts, WalkProviderService};
use crate::outbound::brace_format::interface::BraceFormatPort;
use crate::outbound::format_syntax::interface::FormatSyntaxPort;
use crate::outbound::literal_expression::interface::LiteralExpressionPort;
use crate::outbound::notes::interface::NotesPort;
use crate::outbound::syntax::interface::SyntaxOutboundPort;
use crate::settings::Settings;
use ryo_language::project::interface::{PerFileProject, ProjectUseCase};

/// Link the production worker and dictionary with independently chosen instruments.
pub(crate) fn linked<I>(
    worker: I,
    storage: I,
) -> Result<ryo_language::LanguageConnection<I>, ryo_language::FixedNamesError>
where
    I: ryo_language::Instruments,
{
    let dependencies = ryo_language::ProjectDependencies {
        files: ryo_language::author::concepts::files::factory::new(worker.clone()),
        context: ryo_language::author::concepts::project_context::factory::new(worker.clone()),
    };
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
pub(crate) fn walk() -> WalkProviderService<
    WalkPorts<
        impl SyntaxOutboundPort<QuietKit>,
        impl NotesPort,
        QuietKit,
        impl BraceFormatPort,
        impl FormatSyntaxPort,
        impl LiteralExpressionPort,
        impl ryo_language::walk::interface::LanguageServicePort + Send + Sync + 'static,
        impl crate::domain::fact_notes::interface::FactNotesServicePort,
        impl crate::inbound::use_cases::walk::readers::fills::interface::FillsServicePort<QuietKit>,
    >,
> {
    WalkProviderService::new(crate::factory::worker_ports(
        QuietKit,
        crate::domain::language::factory::new(QuietKit),
        crate::domain::node::service::NodeService,
        Settings::default(),
    ))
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
    crate::inbound::use_cases::walk::factory::new(crate::factory::worker_ports(
        QuietKit,
        SelectedFile,
        crate::domain::node::service::NodeService,
        Settings::default(),
    ))
}

/// Builds the concrete `ProjectUseCase` with all five Python manifest adapters.
#[must_use = "caller resolves Python project manifests through this use case"]
pub(crate) fn project()
-> impl ProjectUseCase<Derived = crate::domain::links::types::Linked> + PerFileProject {
    crate::factory::build_project(
        QuietKit,
        ryo_language::ProjectDependencies {
            files: ryo_language::author::concepts::files::factory::new(QuietKit),
            context: ryo_language::author::concepts::project_context::factory::new(QuietKit),
        },
    )
}

/// Bind the worker separately from tree and dictionary storage.
pub(crate) fn probe<I>(
    worker: I,
    storage: I,
) -> super::contract::RelationProbe<I, impl ryo_language::Cells>
where
    I: ryo_language::Instruments,
{
    super::contract::RelationProbe::new(
        linked(worker, storage.clone()).expect("link python"),
        ryo_language::FileTreeFactory::new(storage),
        ryo_language::CellsService,
    )
}
