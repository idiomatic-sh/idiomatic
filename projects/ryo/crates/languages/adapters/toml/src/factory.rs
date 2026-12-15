//! Link or register this provider with caller-supplied dependencies.
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::TomlScratch;
use crate::domain::key_slots::interface::KeySlotsServicePort;
use crate::domain::model::interface::ModelServicePort;
use crate::domain::relations::collections::relations;
use crate::inbound::use_cases::walk::readers::fills::interface::{
    Readers, RelationReadersServicePort,
};
use ryo_language::project::interface::ProjectUseCase;
use ryo_language::walk::interface::WalkProviderServicePort;
use ryo_language::{
    BoundWalkServicePort as _, Cells as CellsPort, DiagnosticRows, Dictionaries, FilesServicePort,
    FixedNamesError, Instruments, LanguageRegistration, NoPerFileProject,
    ProjectContextServicePort, ProjectDependencies, TextRoles, TreeLookup, Trees,
    WalkDependenciesServicePort, WalkFactoryServicePort,
};

/// Bind the selected inputs once and construct a walk for each reader.
pub(crate) fn build_walk<I, D, Words, Lookup, Cells, Text, Diagnostics>(
    instruments: I,
    dependencies: D,
) -> impl WalkFactoryServicePort<Worker: WalkProviderServicePort<Instruments = I, Scratch = TomlScratch>>
where
    I: Instruments,
    D: WalkDependenciesServicePort<I>,
    D::Worker:
        Fn(I) -> TextRoles<Words, Lookup, Cells, Text, Diagnostics, ()> + Send + Sync + 'static,
    Words: Dictionaries<Instruments = I>,
    Lookup: TreeLookup,
    Cells: CellsPort + Clone + Send + Sync + 'static,
    Text: Trees + Send + Sync + 'static,
    Diagnostics: DiagnosticRows + Send + Sync + 'static,
{
    let selected = D::Bound::from((
        dependencies,
        (
            crate::outbound::syntax::adapters::toml_parser::factory::new,
            crate::domain::language::factory::new,
            crate::domain::syntax::factory::new,
            crate::inbound::use_cases::walk::readers::fills::factory::new,
            crate::domain::file_view::factory::new,
            crate::domain::key_slots::factory::new,
            crate::domain::model::factory::new,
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
    slots: impl KeySlotsServicePort + Clone + Send + Sync + 'static,
    model: impl ModelServicePort + Clone + Send + Sync + 'static,
) -> impl RelationReadersServicePort<I>
where
    I: Instruments,
{
    let documents = crate::domain::documents::factory::new(instruments.clone(), view.clone());
    let walked = crate::domain::walked_documents::factory::new(
        instruments.clone(),
        view.clone(),
        documents,
        slots,
        model,
    );
    let values = crate::domain::walked_values::factory::new(instruments.clone(), view.clone());
    Readers {
        comment: relations::comment::factory::new(instruments.clone(), view.clone()),
        entry: relations::entry::factory::new(instruments.clone(), values.clone(), walked.clone()),
        mapping: relations::mapping::factory::new(
            instruments.clone(),
            walked.clone(),
            view.clone(),
        ),
        sequence_element: relations::sequence_element::factory::new(
            instruments.clone(),
            values.clone(),
            walked,
        ),
        source_location: relations::source_location::factory::new(instruments.clone(), view),
        string_literal: relations::string_literal::factory::new(instruments.clone(), values),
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

/// Registers TOML's concrete walk and project reader with `registrar`.
///
/// # Errors
///
/// Returns `FixedNamesError` if TOML's fixed vocabulary contains an empty or duplicate entry.
pub fn new<I, F, C, R, D, Words, Lookup, Cells, Text, Diagnostics>(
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
    D::Worker:
        Fn(I) -> TextRoles<Words, Lookup, Cells, Text, Diagnostics, ()> + Send + Sync + 'static,
    Words: Dictionaries<Instruments = I>,
    Lookup: TreeLookup,
    Cells: CellsPort + Clone + Send + Sync + 'static,
    Text: Trees + Send + Sync + 'static,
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
