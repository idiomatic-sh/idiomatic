//! Link or register this provider with caller-supplied dependencies.

use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::MarkdownWalk;
use crate::inbound::use_cases::project::use_case::ProjectContract;
use crate::inbound::use_cases::walk::use_case::WalkPorts;
use crate::outbound::syntax::interface::SyntaxOutboundPort;
use ryo_language::Instruments;

/// Bind the parser and its UTF-8 source reader to the provider's kit.
pub(crate) fn build_syntax<I>(instruments: I) -> impl SyntaxOutboundPort<I>
where
    I: Instruments,
{
    crate::outbound::syntax::adapters::pulldown_cmark::factory::new(
        instruments.clone(),
        ryo_language::SourceTextService::owned(instruments),
    )
}

/// Bind the selected inputs once and construct a walk for each reader.
fn build_walk<I, L>(
    instruments: I,
    language: impl Fn(I) -> L + Send + Sync + 'static,
) -> impl ryo_language::WalkFactoryServicePort<
    Worker: ryo_language::walk::interface::WalkProviderServicePort<Instruments = I>,
>
where
    I: Instruments,
    L: ryo_language::walk::interface::LanguageServicePort + Send + Sync + 'static,
{
    move || build_worker(instruments.clone(), language(instruments.clone()))
}

/// Bind every reader to the worker's measuring kit.
fn build_readers<I>(
    instruments: I,
) -> impl crate::inbound::use_cases::walk::service::RelationReaders<I>
where
    I: Instruments,
{
    use crate::domain::relations::collections::relations;
    crate::inbound::use_cases::walk::service::Readers {
        comment: relations::comment::factory::new(instruments.clone()),
        defines: relations::defines::factory::new(instruments.clone()),
        prose: relations::prose::factory::new(instruments.clone()),
        reference: relations::reference::factory::new(instruments.clone()),
        scope: relations::scope::factory::new(instruments.clone()),
        source_location: relations::source_location::factory::new(instruments.clone()),
        string_literal: relations::string_literal::factory::new(instruments.clone()),
        syntax_error: relations::syntax_error::factory::new(instruments),
    }
}

/// Builds the concrete Markdown walk wired with its parser and measuring kit.
pub(crate) fn build_worker<I>(
    instruments: I,
    language: impl ryo_language::walk::interface::LanguageServicePort + Send + Sync + 'static,
) -> MarkdownWalk<
    WalkPorts<
        impl SyntaxOutboundPort<I>,
        I,
        impl ryo_language::walk::interface::LanguageServicePort,
    >,
    I,
    impl crate::inbound::use_cases::walk::service::RelationReaders<I>,
>
where
    I: Instruments,
{
    MarkdownWalk {
        readers: build_readers(instruments.clone()),
        views: FileViewService.opener(instruments.clone()),
        ports: WalkPorts {
            language,
            syntax: build_syntax(instruments.clone()),
            instruments,
        },
    }
}

/// Bind the project use case for both linking and registration.
pub(crate) fn build_project<I>(
    instruments: I,
    files: impl ryo_language::Files + Send + Sync + 'static,
) -> ProjectContract<I, impl ryo_language::Files + Send + Sync>
where
    I: Instruments,
{
    ProjectContract::new(instruments, files)
}

/// Registers Markdown's concrete walk and project reader with `registrar`.
///
/// # Errors
///
/// Returns `FixedNamesError` if Markdown's fixed vocabulary contains an empty or duplicate entry.
pub fn new<I, D, R>(
    instruments: I,
    dependencies: D,
    dictionaries: impl ryo_language::Dictionaries<Instruments = I>,
    registrar: &mut R,
) -> Result<R::Registered, ryo_language::FixedNamesError>
where
    I: Instruments,
    D: ryo_language::Files + Send + Sync + 'static,
    R: ryo_language::LanguageRegistration<I>,
{
    let walk = build_walk(instruments.clone(), crate::domain::language::factory::new);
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
