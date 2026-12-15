//! Link or register this provider with caller-supplied dependencies.

use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::{ParserScratch, TomlScratch};
use crate::inbound::use_cases::walk::{self, readers::fills};
use ryo_language::Instruments;
use ryo_language::walk::interface::SyntaxOutboundPort;

/// Bind the parser and its UTF-8 source reader to the provider's kit.
pub(crate) fn build_syntax<I>(
    instruments: I,
    view: impl FileViewServicePort<Instruments = I>,
) -> impl SyntaxOutboundPort<I, Scratch = ParserScratch>
where
    I: Instruments,
{
    crate::outbound::syntax::adapters::toml_parser::factory::new(
        instruments.clone(),
        view,
        ryo_language::SourceTextService::owned(instruments),
    )
}

/// Bind the selected inputs once and construct a walk for each reader.
fn build_walk<I, L>(
    instruments: I,
    dictionaries: impl ryo_language::Dictionaries<Instruments = I>,
    language: impl Fn(I) -> L + Send + Sync + 'static,
) -> impl ryo_language::WalkFactoryServicePort<
    Worker: ryo_language::walk::interface::WalkProviderServicePort<Instruments = I>,
>
where
    I: Instruments,
    L: ryo_language::walk::interface::LanguageServicePort + Send + Sync + 'static,
{
    move || {
        build_worker(
            instruments.clone(),
            dictionaries.clone(),
            language(instruments.clone()),
        )
    }
}

/// Bind every reader to the worker's measuring kit.
pub(crate) fn build_readers<I>(
    instruments: I,
    dictionaries: impl ryo_language::Dictionaries<Instruments = I>,
    view: impl FileViewServicePort<Instruments = I>,
    slots: impl crate::domain::key_slots::interface::KeySlots + Clone + Send + Sync + 'static,
    model: impl crate::domain::model::interface::Model + Clone + Send + Sync + 'static,
) -> impl fills::interface::RelationReadersServicePort<I>
where
    I: Instruments,
{
    use crate::domain::relations::collections::relations;
    let documents = crate::domain::documents::factory::new(instruments.clone(), view.clone());
    let walked = crate::domain::walked_documents::factory::new(
        instruments.clone(),
        view.clone(),
        documents,
        slots,
        model,
    );
    let values = crate::domain::walked_values::factory::new(instruments.clone(), view.clone());
    fills::interface::Readers {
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
        syntax_error: relations::syntax_error::factory::new(
            instruments.clone(),
            ryo_language::DiagnosticRowsService::new(instruments, dictionaries),
        ),
    }
}

/// Builds the concrete TOML walk wired with its `toml_parser` syntax adapter and measuring kit.
pub(crate) fn build_worker<I>(
    instruments: I,
    dictionaries: impl ryo_language::Dictionaries<Instruments = I>,
    language: impl ryo_language::walk::interface::LanguageServicePort + Send + Sync + 'static,
) -> impl ryo_language::walk::interface::WalkProviderServicePort<Instruments = I, Scratch = TomlScratch>
where
    I: Instruments,
{
    let views = crate::domain::file_view::factory::new(
        instruments.clone(),
        dictionaries.clone(),
        ryo_language::CellsService,
    );
    let model = crate::domain::model::service::ModelService::new(instruments.clone());
    let readers = build_readers(
        instruments.clone(),
        dictionaries,
        views.clone(),
        crate::domain::key_slots::service::KeySlotsService,
        model.clone(),
    );
    let fills = fills::factory::new(instruments.clone(), readers);
    let syntax = build_syntax(instruments.clone(), views.clone());
    walk::factory::new(instruments, syntax, language, views, model, fills)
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

/// Registers TOML's concrete walk and project reader with `registrar`.
///
/// # Errors
///
/// Returns `FixedNamesError` if TOML's fixed vocabulary contains an empty or duplicate entry.
pub fn new<I, F, C, R>(
    instruments: I,
    dependencies: ryo_language::ProjectDependencies<F, C>,
    dictionaries: impl ryo_language::Dictionaries<Instruments = I>,
    registrar: &mut R,
) -> Result<R::Registered, ryo_language::FixedNamesError>
where
    I: Instruments,
    F: ryo_language::FilesServicePort + Send + Sync + 'static,
    C: ryo_language::ProjectContextServicePort + Send + Sync + 'static,
    R: ryo_language::LanguageRegistration<I>,
{
    let walk = build_walk(
        instruments.clone(),
        dictionaries.clone(),
        crate::domain::language::factory::new,
    );
    let project = build_project(instruments.clone(), dependencies);
    ryo_language::link!(
        crate::domain::language::constants::NAME,
        walk: walk,
        project: project,
        dictionaries: dictionaries,
        instruments: instruments,
        register: registrar,
    )
}
