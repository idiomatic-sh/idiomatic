//! Link or register this provider with caller-supplied dependencies.

use crate::domain::file_view::types::HtmlScratch;
use ryo_language::BoundWalkServicePort as _;
use ryo_language::Instruments;
use ryo_language::{TextRoles, WalkDependenciesServicePort};

/// Bind the selected inputs once and construct a walk for each reader.
pub(crate) fn build_walk<I, D, Words, Lookup, Cells, Text, Links, Base, Diagnostics>(
    instruments: I,
    dependencies: D,
) -> impl ryo_language::WalkFactoryServicePort<
    Worker: ryo_language::walk::interface::WalkProviderServicePort<
        Instruments = I,
        Scratch = HtmlScratch,
    >,
>
where
    I: Instruments,
    D: WalkDependenciesServicePort<I>,
    D::Worker: Fn(
            I,
        ) -> TextRoles<
            Words,
            Lookup,
            Cells,
            Text,
            Diagnostics,
            ryo_language::BaseRoles<Links, Base>,
        > + Send
        + Sync
        + 'static,
    Words: ryo_language::Dictionaries<Instruments = I>,
    Lookup: ryo_language::TreeLookup,
    Cells: ryo_language::Cells + Clone + Send + Sync + 'static,
    Text: ryo_language::Trees + Send + Sync + 'static,
    Links: ryo_language::Targets + Send + Sync + 'static,
    Base: ryo_language::Targets + Send + Sync + 'static,
    Diagnostics: ryo_language::DiagnosticRows + Send + Sync + 'static,
{
    let selected = D::Bound::from((
        dependencies,
        (
            crate::outbound::syntax::adapters::swc_html_parser::factory::new,
            crate::domain::language::factory::new,
            crate::domain::syntax::factory::new,
            crate::inbound::use_cases::walk::readers::fills::factory::new,
            crate::domain::file_view::factory::new,
            crate::domain::bases::factory::new,
            build_readers,
        ),
    ));
    move || crate::inbound::use_cases::walk::factory::new(instruments.clone(), selected.parts())
}

/// Bind every reader to the worker's measuring kit.
pub(crate) fn build_readers<I>(
    instruments: I,
    diagnostics: impl ryo_language::DiagnosticRows + Send + Sync + 'static,
    view: impl crate::domain::file_view::interface::FileViewServicePort<I>
    + Clone
    + Send
    + Sync
    + 'static,
) -> impl crate::inbound::use_cases::walk::readers::fills::interface::RelationReadersServicePort<I>
where
    I: Instruments,
{
    use crate::domain::relations::collections::relations;
    let values = crate::domain::walked_values::factory::new(instruments.clone(), view.clone());
    crate::inbound::use_cases::walk::readers::fills::interface::Readers {
        comment: relations::comment::factory::new(instruments.clone(), view.clone()),
        defines: relations::defines::factory::new(instruments.clone(), values.clone()),
        prose: relations::prose::factory::new(instruments.clone(), values.clone()),
        reference: relations::reference::factory::new(instruments.clone(), values.clone()),
        scope: relations::scope::factory::new(instruments.clone(), values),
        source_location: relations::source_location::factory::new(
            instruments.clone(),
            view.clone(),
        ),
        string_literal: relations::string_literal::factory::new(instruments.clone(), view),
        syntax_error: relations::syntax_error::factory::new(instruments, diagnostics),
    }
}

/// Bind the project use case for both linking and registration.
pub(crate) fn build_project<I, F, C>(
    instruments: I,
    dependencies: ryo_language::ProjectDependencies<F, C>,
) -> impl ryo_language::project::interface::ProjectUseCase<
    Derived = (),
    PerFile = ryo_language::NoPerFileProject,
>
where
    I: Instruments,
    F: ryo_language::FilesServicePort + Send + Sync + 'static,
    C: ryo_language::ProjectContextServicePort + Send + Sync + 'static,
{
    crate::inbound::use_cases::project::factory::new(instruments, dependencies)
}

/// Registers HTML's concrete walk and project reader with `registrar`.
///
/// # Errors
///
/// Returns `FixedNamesError` if HTML's fixed vocabulary contains an empty or duplicate entry.
pub fn new<I, F, C, R, D, Words, Lookup, Cells, Text, Links, Base, Diagnostics>(
    instruments: I,
    dependencies: D,
    dictionaries: impl ryo_language::Dictionaries<Instruments = I>,
    registrar: &mut R,
) -> Result<R::Registered, ryo_language::FixedNamesError>
where
    I: Instruments,
    F: ryo_language::FilesServicePort + Send + Sync + 'static,
    C: ryo_language::ProjectContextServicePort + Send + Sync + 'static,
    D: WalkDependenciesServicePort<I>,
    D::Project: Fn() -> ryo_language::ProjectDependencies<F, C>,
    D::Worker: Fn(
            I,
        ) -> TextRoles<
            Words,
            Lookup,
            Cells,
            Text,
            Diagnostics,
            ryo_language::BaseRoles<Links, Base>,
        > + Send
        + Sync
        + 'static,
    Words: ryo_language::Dictionaries<Instruments = I>,
    Lookup: ryo_language::TreeLookup,
    Cells: ryo_language::Cells + Clone + Send + Sync + 'static,
    Text: ryo_language::Trees + Send + Sync + 'static,
    Links: ryo_language::Targets + Send + Sync + 'static,
    Base: ryo_language::Targets + Send + Sync + 'static,
    Diagnostics: ryo_language::DiagnosticRows + Send + Sync + 'static,
    R: ryo_language::LanguageRegistration<I>,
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
