//! Link or register this provider with caller-supplied dependencies.
use ryo_language::FileTrees as _;

use crate::domain::bases::{interface::Bases as _, service::BasesService};
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::HtmlScratch;
use crate::inbound::use_cases::walk::{self, readers::fills};
use ryo_language::Instruments;

/// Bind the parser and its source and base URL readers to the worker's instruments.
pub(crate) fn build_syntax<I>(
    instruments: I,
) -> impl ryo_language::walk::interface::SyntaxOutboundPort<I, Scratch = ()>
where
    I: Instruments,
{
    crate::outbound::syntax::adapters::swc_html_parser::factory::new(
        instruments.clone(),
        BasesService.reader(instruments.clone()),
        ryo_language::SourceTextService::owned(instruments),
    )
}

/// Bind the selected inputs once and construct a walk for each reader.
fn build_walk<I, L>(
    instruments: I,
    dictionaries: impl ryo_language::Dictionaries<Instruments = I>,
    lookup: impl ryo_language::TreeLookup,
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
            lookup.clone(),
            language(instruments.clone()),
        )
    }
}

/// Bind every reader to the worker's measuring kit.
pub(crate) fn build_readers<I>(
    instruments: I,
    dictionaries: impl ryo_language::Dictionaries<Instruments = I>,
    view: impl FileViewServicePort<I> + Clone + Send + Sync + 'static,
) -> impl fills::interface::RelationReadersServicePort<I>
where
    I: Instruments,
{
    use crate::domain::relations::collections::relations;
    let values = crate::domain::walked_values::factory::new(instruments.clone(), view.clone());
    fills::interface::Readers {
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
        syntax_error: relations::syntax_error::factory::new(
            instruments.clone(),
            ryo_language::DiagnosticRowsService::new(instruments, dictionaries),
        ),
    }
}

/// Builds the concrete HTML walk wired with its parser and measuring kit.
pub(crate) fn build_worker<I>(
    instruments: I,
    dictionaries: impl ryo_language::Dictionaries<Instruments = I>,
    lookup: impl ryo_language::TreeLookup,
    language: impl ryo_language::walk::interface::LanguageServicePort + Send + Sync + 'static,
) -> impl ryo_language::walk::interface::WalkProviderServicePort<Instruments = I, Scratch = HtmlScratch>
where
    I: Instruments,
{
    let views = crate::domain::file_view::factory::new(
        instruments.clone(),
        dictionaries.clone(),
        lookup,
        |file, at| ryo_language::Cells::node_id(&ryo_language::CellsService, file, at),
    );
    let readers = build_readers(instruments.clone(), dictionaries, views.clone());
    let fills = fills::factory::new(instruments.clone(), readers);
    let syntax = build_syntax(instruments.clone());
    walk::factory::new(instruments, syntax, language, views, fills)
}

/// Builds the concrete HTML project reader.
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
        registrar.trees().lookup().clone(),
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
