//! Link or register this provider with caller-supplied dependencies.
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::CssScratch;
use crate::domain::relations::collections::relations;
use crate::domain::walked_targets::interface::WalkedTargetsServicePort;
use crate::inbound::use_cases::walk::readers::fills::interface::{
    Readers, RelationReadersServicePort,
};
use ryo_language::project::interface::ProjectUseCase;
use ryo_language::walk::interface::WalkProviderServicePort;
use ryo_language::{
    BoundWalkServicePort as _, Cells as CellsPort, DiagnosticRows, Dictionaries, FilesServicePort,
    FixedNamesError, Instruments, LanguageRegistration, NoPerFileProject,
    ProjectContextServicePort, ProjectDependencies, Symbol, TargetRoles, Targets as TargetsPort,
    TextRoles, TreeLookup, Trees, UnknownReason, WalkDependenciesServicePort,
    WalkFactoryServicePort,
};

/// Bind the selected inputs once and construct a walk for each reader.
pub(crate) fn build_walk<I, D, Words, Lookup, Cells, Text, Targets, Encode, Diagnostics>(
    instruments: I,
    dependencies: D,
) -> impl WalkFactoryServicePort<Worker: WalkProviderServicePort<Instruments = I, Scratch = CssScratch>>
where
    I: Instruments,
    D: WalkDependenciesServicePort<I>,
    D::Worker: Fn(I) -> TextRoles<Words, Lookup, Cells, Text, Diagnostics, TargetRoles<Targets, Encode>>
        + Send
        + Sync
        + 'static,
    Words: Dictionaries<Instruments = I>,
    Lookup: TreeLookup,
    Cells: CellsPort + Clone + Send + Sync + 'static,
    Text: Trees + Send + Sync + 'static,
    Targets: TargetsPort + Clone + Send + Sync + 'static,
    Encode: Fn(UnknownReason) -> Symbol + Clone + Send + Sync + 'static,
    Diagnostics: DiagnosticRows + Send + Sync + 'static,
{
    let selected = D::Bound::from((
        dependencies,
        (
            crate::outbound::syntax::adapters::cssparser::factory::new,
            crate::domain::language::factory::new,
            crate::domain::syntax::factory::new,
            crate::inbound::use_cases::walk::readers::fills::factory::new,
            crate::domain::file_view::factory::new,
            crate::domain::nodes::factory::new,
            crate::domain::tokens::factory::new,
            crate::domain::walked_targets::factory::new,
            build_readers,
        ),
    ));
    move || crate::inbound::use_cases::walk::factory::new(instruments.clone(), selected.parts())
}

/// Bind every reader to the worker's measuring kit.
pub(crate) fn build_readers<I>(
    instruments: I,
    diagnostics: impl DiagnosticRows + Send + Sync + 'static,
    view: impl FileViewServicePort<Instruments = I> + Clone,
    targets: impl WalkedTargetsServicePort<I> + Clone,
) -> impl RelationReadersServicePort<I>
where
    I: Instruments,
{
    Readers {
        comment: relations::comment::factory::new(instruments.clone(), view.clone()),
        reference: relations::reference::factory::new(instruments.clone(), targets.clone()),
        source_location: relations::source_location::factory::new(instruments.clone(), view),
        static_import: relations::static_import::factory::new(instruments.clone(), targets.clone()),
        string_literal: relations::string_literal::factory::new(instruments.clone(), targets),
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

/// Registers CSS's concrete walk and project reader with `registrar`.
///
/// # Errors
///
/// Returns `FixedNamesError` if CSS's fixed vocabulary contains an empty or duplicate entry.
pub fn new<I, F, C, R, D, Words, Lookup, Cells, Text, Targets, Encode, Diagnostics>(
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
    D::Worker: Fn(I) -> TextRoles<Words, Lookup, Cells, Text, Diagnostics, TargetRoles<Targets, Encode>>
        + Send
        + Sync
        + 'static,
    Words: Dictionaries<Instruments = I>,
    Lookup: TreeLookup,
    Cells: CellsPort + Clone + Send + Sync + 'static,
    Text: Trees + Send + Sync + 'static,
    Targets: TargetsPort + Clone + Send + Sync + 'static,
    Encode: Fn(UnknownReason) -> Symbol + Clone + Send + Sync + 'static,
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
