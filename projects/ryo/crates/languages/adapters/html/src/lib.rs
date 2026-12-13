#![cfg_attr(doc, doc = include_str!("../README.md"))]
#![cfg_attr(not(doc), doc = env!("CARGO_PKG_DESCRIPTION"))]

pub(crate) mod inbound;
pub(crate) mod outbound;

mod domain;
mod types;

use crate::domain::bases::{interface::Bases as _, service::BasesService};
use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::HtmlWalk;
use crate::inbound::use_cases::project::use_case::ProjectContract;
use crate::inbound::use_cases::walk::use_case::WalkPorts;
use crate::outbound::syntax::factory::swc_html_parser;
use crate::outbound::syntax::interface::SyntaxPort;
use ryo_language::{FixedNamesError, Instruments, LanguageConnection, LanguageRegistration};

/// File worker and its reader for diagnostics from the parser.
type ProviderFills<I> = ryo_language::FillService<
    I,
    ryo_language::CatalogService,
    ryo_language::DiagnosticRowsService<ryo_language::CellsService, I>,
>;

/// Builds the concrete HTML walk wired with its parser and measuring kit.
fn build_walk<I>(instruments: I) -> HtmlWalk<WalkPorts<impl SyntaxPort, I>, I, ProviderFills<I>>
where
    I: Instruments,
{
    HtmlWalk {
        fills: ryo_language::FillService::with_readers(
            ryo_language::CatalogService,
            instruments.clone(),
            ryo_language::DiagnosticRowsService::new(
                ryo_language::CellsService,
                instruments.clone(),
            ),
        ),
        views: FileViewService.opener(instruments.clone()),
        ports: WalkPorts {
            language: domain::language::service::LanguageService::new(instruments.clone()),
            syntax: swc_html_parser(
                instruments.clone(),
                BasesService.reader(instruments.clone()),
            ),
            instruments,
        },
    }
}

/// Builds the concrete HTML project reader.
fn build_project<I>(instruments: I) -> ProjectContract<I, ryo_language::FilesService<I>>
where
    I: Instruments,
{
    ProjectContract::new(
        instruments.clone(),
        ryo_language::FilesService::new(instruments),
    )
}

/// The HTML language, composed over its syntax port: what an edge links to read HTML.
///
/// # Errors
///
/// Returns `FixedNamesError` if the language's fixed vocabulary contains an empty or duplicate entry.
pub fn linked<I>(instruments: I) -> Result<LanguageConnection<I>, FixedNamesError>
where
    I: Instruments,
{
    let walk = build_walk(instruments.clone());
    let project = build_project(instruments.clone());
    ryo_language::link!(
        domain::language::constants::NAME,
        walk: walk,
        project: project,
        dictionaries: ryo_language::DictionaryFactory::new(instruments.clone()),
        instruments: instruments,
    )
}

/// Registers the HTML language's concrete walk and project reader with `registrar`.
///
/// # Errors
///
/// Returns `FixedNamesError` if the language's fixed vocabulary contains an empty or duplicate entry.
pub fn register<I, R>(
    instruments: I,
    dictionaries: impl ryo_language::Dictionaries<Instruments = I>,
    registrar: &mut R,
) -> Result<R::Registered, FixedNamesError>
where
    I: Instruments,
    R: LanguageRegistration<I>,
{
    let walk = build_walk(instruments.clone());
    let project = build_project(instruments.clone());
    ryo_language::link!(
        domain::language::constants::NAME,
        walk: walk,
        project: project,
        dictionaries: dictionaries,
        instruments: instruments,
        register: registrar,
    )
}

#[cfg(test)]
pub(crate) mod cases;

#[cfg(test)]
pub(crate) mod fixtures;

#[cfg(test)]
mod lib_test;
