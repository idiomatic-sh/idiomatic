//! Link or register this provider with caller-supplied dependencies.

use crate::domain::bases::{interface::Bases as _, service::BasesService};
use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::HtmlWalk;
use crate::inbound::use_cases::project::use_case::ProjectContract;
use crate::inbound::use_cases::walk::use_case::WalkPorts;
use crate::outbound::syntax::factory::swc_html_parser;
use crate::outbound::syntax::interface::SyntaxPort;
use ryo_language::Instruments;

/// Builds the concrete HTML walk wired with its parser and measuring kit.
pub(crate) fn build_walk<I>(
    instruments: I,
    language: impl ryo_language::walk::interface::LanguageServicePort + Send + Sync + 'static,
) -> HtmlWalk<
    WalkPorts<impl SyntaxPort, I, impl ryo_language::walk::interface::LanguageServicePort>,
    I,
>
where
    I: Instruments,
{
    HtmlWalk {
        views: FileViewService.opener(instruments.clone()),
        ports: WalkPorts {
            language,
            syntax: swc_html_parser(
                instruments.clone(),
                BasesService.reader(instruments.clone()),
                ryo_language::SourceTextService::owned(instruments.clone()),
            ),
            instruments,
        },
    }
}

/// Builds the concrete HTML project reader.
pub(crate) fn build_project<I>(
    instruments: I,
    files: impl ryo_language::Files + Send + Sync + 'static,
) -> ProjectContract<I, impl ryo_language::Files + Send + Sync>
where
    I: Instruments,
{
    ProjectContract::new(instruments, files)
}

/// Registers HTML's concrete walk and project reader with `registrar`.
///
/// # Errors
///
/// Returns `FixedNamesError` if HTML's fixed vocabulary contains an empty or duplicate entry.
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
    let language = crate::domain::language::factory::new(instruments.clone());
    let walk = build_walk(instruments.clone(), language);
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
