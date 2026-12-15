//! Link or register this provider with caller-supplied dependencies.

use crate::domain::file_view::types::{CssScratch, ParserScratch};
use crate::domain::file_view::{self, interface::FileViewServicePort};
use crate::domain::walked_targets::{self, interface::WalkedTargetsServicePort};
use crate::inbound::use_cases::walk::{self, readers::fills};
use ryo_language::walk::interface::{SyntaxOutboundPort, SyntaxServicePort};
use ryo_language::{Instruments, Terms as _};

/// Select the worker's file view.
pub(crate) fn build_view<I>(
    instruments: I,
    dictionaries: impl ryo_language::Dictionaries<Instruments = I>,
    grammar: impl SyntaxServicePort + Clone + Send + Sync + 'static,
) -> impl FileViewServicePort<Instruments = I> + Clone
where
    I: Instruments,
{
    file_view::factory::new(instruments, dictionaries, move |file, at| {
        grammar.node(file, at)
    })
}

/// Share the selected view between the parser and target readers.
pub(crate) fn build_targets<I>(
    instruments: I,
    view: impl FileViewServicePort<Instruments = I> + Clone,
) -> impl WalkedTargetsServicePort<I> + Clone
where
    I: Instruments,
{
    walked_targets::factory::new(instruments, view, ryo_language::TargetsService, |reason| {
        ryo_language::TermsService.unknown_symbol(reason)
    })
}

/// Bind the parser and its UTF-8 source reader to the provider's kit.
pub(crate) fn build_syntax<I>(
    instruments: I,
    view: impl FileViewServicePort<Instruments = I>,
    targets: impl WalkedTargetsServicePort<I>,
) -> impl SyntaxOutboundPort<I, Scratch = ParserScratch>
where
    I: Instruments,
{
    crate::outbound::syntax::adapters::cssparser::factory::new(
        instruments.clone(),
        ryo_language::SourceTextService::owned(instruments),
        view,
        targets,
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
            language(instruments.clone()),
            crate::domain::syntax::factory::new(
                instruments.clone(),
                ryo_language::CellsService,
                lookup.clone(),
            ),
        )
    }
}

/// Bind every reader to the worker's measuring kit.
pub(crate) fn build_readers<I>(
    instruments: I,
    dictionaries: impl ryo_language::Dictionaries<Instruments = I>,
    view: impl FileViewServicePort<Instruments = I> + Clone,
    targets: impl WalkedTargetsServicePort<I> + Clone,
) -> impl fills::interface::RelationReadersServicePort<I>
where
    I: Instruments,
{
    use crate::domain::relations::collections::relations;
    fills::interface::Readers {
        comment: relations::comment::factory::new(instruments.clone(), view.clone()),
        reference: relations::reference::factory::new(instruments.clone(), targets.clone()),
        source_location: relations::source_location::factory::new(instruments.clone(), view),
        static_import: relations::static_import::factory::new(instruments.clone(), targets.clone()),
        string_literal: relations::string_literal::factory::new(instruments.clone(), targets),
        syntax_error: relations::syntax_error::factory::new(
            instruments.clone(),
            ryo_language::DiagnosticRowsService::new(instruments, dictionaries),
        ),
    }
}

/// Builds the concrete CSS walk wired with its `cssparser` adapter and measuring kit.
pub(crate) fn build_worker<I>(
    instruments: I,
    dictionaries: impl ryo_language::Dictionaries<Instruments = I>,
    language: impl ryo_language::walk::interface::LanguageServicePort + Send + Sync + 'static,
    grammar: impl SyntaxServicePort + Clone + Send + Sync + 'static,
) -> impl ryo_language::walk::interface::WalkProviderServicePort<Instruments = I, Scratch = CssScratch>
where
    I: Instruments,
{
    let views = build_view(instruments.clone(), dictionaries.clone(), grammar.clone());
    let targets = build_targets(instruments.clone(), views.clone());
    let readers = build_readers(
        instruments.clone(),
        dictionaries,
        views.clone(),
        targets.clone(),
    );
    let fills = fills::factory::new(instruments.clone(), readers);
    let syntax = build_syntax(instruments.clone(), views.clone(), targets);
    walk::factory::new(instruments, syntax, language, grammar, views, fills)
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

/// Registers CSS's concrete walk and project reader with `registrar`.
///
/// # Errors
///
/// Returns `FixedNamesError` if CSS's fixed vocabulary contains an empty or duplicate entry.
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
        ryo_language::FileTrees::lookup(registrar.trees()).clone(),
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
