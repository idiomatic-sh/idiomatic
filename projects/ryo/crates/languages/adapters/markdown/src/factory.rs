//! Link or register this provider with caller-supplied dependencies.

use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::MarkdownScratch;
use crate::domain::file_view::types::ParserScratch;
use crate::inbound::use_cases::walk::{self, readers::fills};
use ryo_language::walk::interface::SyntaxOutboundPort;
use ryo_language::{Cells as _, Instruments};

/// Bind the worker's file operations to the catalog cell codec and target policy.
pub(crate) fn build_view<I>(
    instruments: I,
    dictionaries: impl ryo_language::Dictionaries<Instruments = I>,
) -> impl FileViewServicePort<Instruments = I>
where
    I: Instruments,
{
    crate::domain::file_view::factory::new(
        instruments,
        dictionaries,
        |file, at| ryo_language::CellsService.node_id(file, at),
        ryo_language::TargetsService,
    )
}

/// Bind the parser and its UTF-8 source reader to the provider's kit.
pub(crate) fn build_syntax<I>(
    instruments: I,
    view: impl FileViewServicePort<Instruments = I>,
) -> impl SyntaxOutboundPort<I, Scratch = ParserScratch>
where
    I: Instruments,
{
    crate::outbound::syntax::adapters::pulldown_cmark::factory::new(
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
            build_view(instruments.clone(), dictionaries.clone()),
        )
    }
}

/// Bind every reader to the worker's measuring kit.
pub(crate) fn build_readers<I>(
    instruments: I,
    dictionaries: impl ryo_language::Dictionaries<Instruments = I>,
    view: impl FileViewServicePort<Instruments = I>,
) -> impl fills::interface::RelationReadersServicePort<I>
where
    I: Instruments,
{
    use crate::domain::relations::collections::relations;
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
    fills::interface::Readers {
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
        syntax_error: relations::syntax_error::factory::new(
            instruments.clone(),
            ryo_language::DiagnosticRowsService::new(instruments, dictionaries),
        ),
    }
}

/// Builds the concrete Markdown walk wired with its parser and measuring kit.
pub(crate) fn build_worker<I>(
    instruments: I,
    dictionaries: impl ryo_language::Dictionaries<Instruments = I>,
    language: impl ryo_language::walk::interface::LanguageServicePort + Send + Sync + 'static,
    views: impl FileViewServicePort<Instruments = I>,
) -> impl ryo_language::walk::interface::WalkProviderServicePort<
    Instruments = I,
    Scratch = MarkdownScratch,
>
where
    I: Instruments,
{
    let readers = build_readers(instruments.clone(), dictionaries, views.clone());
    let fills = fills::factory::new(instruments.clone(), readers);
    let syntax = build_syntax(instruments.clone(), views.clone());
    walk::factory::new(instruments, syntax, language, views, fills)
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

/// Registers Markdown's concrete walk and project reader with `registrar`.
///
/// # Errors
///
/// Returns `FixedNamesError` if Markdown's fixed vocabulary contains an empty or duplicate entry.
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
