//! Link or register this provider with caller-supplied dependencies.
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::relations::collections::relations;
use crate::inbound::use_cases::walk::readers::fills::interface::{
    Readers, RelationReadersServicePort,
};
use ryo_language::CatalogServicePort;
use ryo_language::CellsServicePort as CellsPort;
use ryo_language::DescriptionServicePort;
use ryo_language::Instruments;
use ryo_language::InternServicePort as Dictionaries;
use ryo_language::TreeLookupServicePort as TreeLookup;
use ryo_language::author::concepts::diagnostics::interface::DiagnosticsServicePort as DiagnosticRows;
use ryo_language::author::concepts::files::interface::FilesServicePort;
use ryo_language::author::concepts::project_context::interface::ProjectContextServicePort;
use ryo_language::author::concepts::source_trees::interface::SourceTreesServicePort as Trees;
use ryo_language::author::concepts::targets::interface::TargetsServicePort as TargetsPort;
use ryo_language::author::errors::FixedNamesError;
use ryo_language::author::types::ProjectDependencies;
use ryo_language::connection::types::LanguageConnection;
use ryo_language::project::concepts::linked::interface::LinkedServicePort;
use ryo_language::project::concepts::provider::interface::ProviderServicePort;
use ryo_language::project::concepts::provider::types::NoPerFileReader as NoPerFileProject;
use ryo_language::project::interface::ProjectServicePort;
use ryo_language::project::types::TextRoles;
use ryo_language::walk::concepts::bound_walk::interface::BoundWalkServicePort as _;
use ryo_language::walk::concepts::numbered::interface::NumberedServicePort;
use ryo_language::walk::concepts::registrar::interface::RegistrarServicePort;
use ryo_language::walk::concepts::walk_factory::interface::WalkFactoryServicePort;
use ryo_language::walk::concepts::walk_provider::interface::WalkProviderServicePort;

/// Bind the selected inputs once and construct a walk for each reader.
pub(crate) fn build_walk<I, D, Words, Lookup, Cells, Text, Targets, Diagnostics>(
    instruments: I,
    dependencies: D,
) -> impl WalkFactoryServicePort<Worker: WalkProviderServicePort<Instruments = I>>
where
    I: Instruments,
    D: Fn(I) -> TextRoles<Words, Lookup, Cells, Text, Diagnostics, Targets> + Send + Sync + 'static,
    Words: Dictionaries<Instruments = I>,
    Lookup: TreeLookup,
    Cells: CellsPort + Clone + Send + Sync + 'static,
    Text: Trees + Send + Sync + 'static,
    Targets: TargetsPort + Clone + Send + Sync + 'static,
    Diagnostics: DiagnosticRows + Send + Sync + 'static,
{
    let selected = ryo_language::walk::concepts::bound_walk::factory::new(
        instruments.clone(),
        dependencies,
        (
            crate::outbound::syntax::adapters::pulldown_cmark::factory::new,
            crate::domain::language::factory::new,
            crate::domain::syntax::factory::new,
            crate::inbound::use_cases::walk::readers::fills::factory::new,
            crate::domain::file_view::factory::new,
            crate::domain::buffers::factory::new,
            build_readers,
        ),
    );
    move || crate::inbound::use_cases::walk::factory::new(instruments.clone(), selected.parts())
}

/// Bind every reader to the worker's measuring kit.
pub(crate) fn build_readers<I>(
    instruments: I,
    diagnostics: impl DiagnosticRows + Send + Sync + 'static,
    view: impl FileViewServicePort<Instruments = I>,
) -> impl RelationReadersServicePort<I>
where
    I: Instruments,
{
    let model = crate::domain::walked_model::factory::new(instruments.clone(), view.clone());
    let inline = crate::domain::inline_prose::factory::new(instruments.clone(), view.clone());
    let labels = crate::domain::labels::factory::new(instruments.clone());
    let scopes = crate::domain::model::factory::new(instruments.clone());
    let prose = crate::domain::walked_prose::factory::new(
        instruments.clone(),
        view.clone(),
        model.clone(),
        inline,
        labels,
    );
    Readers {
        comment: relations::comment::factory::new(instruments.clone(), view.clone()),
        defines: relations::defines::factory::new(
            instruments.clone(),
            model.clone(),
            prose.clone(),
        ),
        prose: relations::prose::factory::new(instruments.clone(), model.clone(), prose.clone()),
        reference: relations::reference::factory::new(
            instruments.clone(),
            view.clone(),
            model.clone(),
        ),
        scope: relations::scope::factory::new(instruments.clone(), view.clone(), model, scopes),
        source_location: relations::source_location::factory::new(instruments.clone(), view),
        string_literal: relations::string_literal::factory::new(instruments.clone(), prose),
        syntax_error: relations::syntax_error::factory::new(instruments, diagnostics),
    }
}

/// Bind the project use case for both linking and registration.
pub(crate) fn build_project<I, F, C>(
    instruments: I,
    dependencies: ProjectDependencies<F, C>,
) -> impl ProviderServicePort<Derived = (), PerFile = NoPerFileProject>
where
    I: Instruments,
    F: FilesServicePort + Send + Sync + 'static,
    C: ProjectContextServicePort + Send + Sync + 'static,
{
    crate::inbound::use_cases::project::factory::new(instruments, dependencies)
}

/// Registers Markdown's concrete walk and project reader with `registrar`.
///
/// The registration encoder and worker cells must agree on the wire format.
/// Their instruments can differ so storage and worker measurements stay separate.
///
/// # Errors
///
/// Returns `FixedNamesError` if Markdown's fixed vocabulary contains an empty or duplicate entry.
pub fn new<
    I,
    ProjectSelection,
    WorkerPolicy,
    F,
    C,
    R,
    D,
    Words,
    Lookup,
    Cells,
    Text,
    Targets,
    Diagnostics,
    RegistrationWords,
    Encoder,
    Catalog,
    Description,
>(
    dependencies: D,
    dictionaries: RegistrationWords,
    cells: Encoder,
    catalog: Catalog,
    description: Description,
    registrar: &R,
) -> Result<
    LanguageConnection<
        impl NumberedServicePort
        + 'static
        + use<
            I,
            ProjectSelection,
            WorkerPolicy,
            F,
            C,
            R,
            D,
            Words,
            Lookup,
            Cells,
            Text,
            Targets,
            Diagnostics,
            RegistrationWords,
            Encoder,
            Catalog,
            Description,
        >,
        impl LinkedServicePort
        + 'static
        + use<
            I,
            ProjectSelection,
            WorkerPolicy,
            F,
            C,
            R,
            D,
            Words,
            Lookup,
            Cells,
            Text,
            Targets,
            Diagnostics,
            RegistrationWords,
            Encoder,
            Catalog,
            Description,
        >,
    >,
    FixedNamesError,
>
where
    Description: DescriptionServicePort + Send + Sync + 'static,
    Catalog: CatalogServicePort + Send + Sync + 'static,
    Encoder: CellsPort + Send + Sync + 'static,
    RegistrationWords: Dictionaries<Instruments = I>,
    I: Instruments,
    F: FilesServicePort + Send + Sync + 'static,
    C: ProjectContextServicePort + Send + Sync + 'static,
    D: ProjectServicePort<
            I,
            ProjectSelection,
            WorkerPolicy,
            Project = ProjectSelection,
            Worker = WorkerPolicy,
        >,
    D::Project: Fn() -> ProjectDependencies<F, C>,
    D::Worker: Fn(I) -> TextRoles<Words, Lookup, Cells, Text, Diagnostics, Targets>
        + Send
        + Sync
        + 'static,
    Words: Dictionaries<Instruments = I>,
    Lookup: TreeLookup,
    Cells: CellsPort + Clone + Send + Sync + 'static,
    Text: Trees + Send + Sync + 'static,
    Targets: TargetsPort + Clone + Send + Sync + 'static,
    Diagnostics: DiagnosticRows + Send + Sync + 'static,
    R: RegistrarServicePort,
{
    let project_inputs = dependencies.project();
    let selection = ProjectServicePort::into_worker(dependencies);
    let instruments = selection.instruments;
    let walk = build_walk(instruments.clone(), selection.worker);
    let project = build_project(instruments.clone(), project_inputs);
    ryo_language::link!(
        crate::domain::language::constants::NAME,
        walk: walk,
        project: project,
        dictionaries: dictionaries,
        cells: cells,
        catalog: catalog,
        description: description,
        instruments: instruments,
        register: registrar,
    )
}
