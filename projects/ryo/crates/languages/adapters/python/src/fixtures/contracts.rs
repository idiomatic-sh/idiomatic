//! The contracts of the language over its own ports, for this provider's own unit tests.

use super::contract::QuietKit;
use crate::inbound::use_cases::walk::use_case::{WalkPorts, WalkProviderService};
use crate::outbound::brace_format::interface::BraceFormatPort;
use crate::outbound::format_syntax::interface::FormatSyntaxPort;
use crate::outbound::literal_expression::interface::LiteralExpressionPort;
use crate::outbound::notes::interface::NotesPort;
use crate::outbound::syntax::interface::SyntaxOutboundPort;
use crate::settings::Settings;
use ryo_language::ProjectInputsServicePort as _;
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
        files: ryo_language::factory::new(worker.clone()).files(),
        context: ryo_language::factory::new(worker.clone()).context(),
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
        impl crate::domain::string_annotations::interface::StringAnnotationsServicePort
        + Send
        + Sync
        + 'static,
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
            files: ryo_language::factory::new(QuietKit).files(),
            context: ryo_language::factory::new(QuietKit).context(),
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

/// Select the real namespace traversal for semantic row tests.
pub(crate) fn lookup()
-> impl crate::domain::lookup_path::interface::LookupPathServicePort + Clone + Send + Sync + 'static
{
    crate::domain::lookup_path::factory::new(
        crate::domain::model_lexical::service::ModelLexicalService,
        crate::domain::model_names::service::ModelNamesService,
        crate::factory::lexical_facts(crate::domain::node::service::NodeService, QuietKit),
        crate::domain::model_declarations::service::ModelDeclarationsService,
        crate::domain::model_definitions::service::ModelDefinitionsService,
        QuietKit,
    )
}

/// Select binding projections for keyed and whole-file cases.
pub(crate) fn bindings()
-> impl crate::domain::binding_facts::interface::BindingFactsServicePort + Clone + Send + Sync + 'static
{
    crate::domain::binding_facts::factory::new(
        crate::domain::model_lexical::service::ModelLexicalService,
        crate::domain::model_names::service::ModelNamesService,
        crate::factory::lexical_facts(crate::domain::node::service::NodeService, QuietKit),
        lookup(),
        QuietKit,
    )
}
