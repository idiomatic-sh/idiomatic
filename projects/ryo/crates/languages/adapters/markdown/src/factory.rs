//! Link or register this provider with caller-supplied dependencies.
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::MarkdownScratch;
use crate::domain::relations::collections::relations;
use crate::inbound::use_cases::walk::readers::fills::interface::{
    Readers, RelationReadersServicePort,
};
use ryo_language::project::interface::ProjectUseCase;
use ryo_language::walk::interface::WalkProviderServicePort;
use ryo_language::{
    BoundWalkServicePort as _, Cells as CellsPort, DiagnosticRows, Dictionaries, FilesServicePort,
    FixedNamesError, Instruments, LanguageRegistration, NoPerFileProject,
    ProjectContextServicePort, ProjectDependencies, Targets as TargetsPort, TextRoles, TreeLookup,
    Trees, WalkDependenciesServicePort, WalkFactoryServicePort,
};

/// Bind the selected inputs once and construct a walk for each reader.
pub(crate) fn build_walk<I, D, Words, Lookup, Cells, Text, Targets, Diagnostics>(
    instruments: I,
    dependencies: D,
) -> impl WalkFactoryServicePort<
    Worker: WalkProviderServicePort<Instruments = I, Scratch = MarkdownScratch>,
>
where
    I: Instruments,
    D: WalkDependenciesServicePort<I>,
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
{
    let selected = D::Bound::from((
        dependencies,
        (
            crate::outbound::syntax::adapters::pulldown_cmark::factory::new,
            crate::domain::language::factory::new,
            crate::domain::syntax::factory::new,
            crate::inbound::use_cases::walk::readers::fills::factory::new,
            crate::domain::file_view::factory::new,
            build_readers,
        ),
    ));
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
) -> impl ProjectUseCase<Derived = (), PerFile = NoPerFileProject>
where
    I: Instruments,
    F: FilesServicePort + Send + Sync + 'static,
    C: ProjectContextServicePort + Send + Sync + 'static,
{
    crate::inbound::use_cases::project::factory::new(instruments, dependencies)
}

/// Registers Markdown's concrete walk and project reader with `registrar`.
///
/// # Errors
///
/// Returns `FixedNamesError` if Markdown's fixed vocabulary contains an empty or duplicate entry.
pub fn new<I, F, C, R, D, Words, Lookup, Cells, Text, Targets, Diagnostics>(
    instruments: I,
    dependencies: D,
    dictionaries: impl Dictionaries<Instruments = I>,
    registrar: &mut R,
) -> Result<R::Registered, FixedNamesError>
where
    I: Instruments,
    F: FilesServicePort + Send + Sync + 'static,
    C: ProjectContextServicePort + Send + Sync + 'static,
    D: WalkDependenciesServicePort<I>,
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
    R: LanguageRegistration<I>,
{
    let project_inputs = dependencies.project();
    let walk = build_walk(instruments.clone(), dependencies);
    let project = build_project(instruments.clone(), project_inputs);
    ryo_language::link!(
        crate::domain::language::constants::NAME,
        walk: walk,
        project: project,
        dictionaries: dictionaries,
        instruments: instruments,
        register: registrar,
    )
}
