#![cfg_attr(doc, doc = include_str!("../README.md"))]
#![cfg_attr(not(doc), doc = env!("CARGO_PKG_DESCRIPTION"))]

pub(crate) mod inbound;
pub(crate) mod outbound;

mod domain;
mod types;

use crate::domain::file_view::interface::FileView;
use crate::domain::file_view::service::FileViewService;
use crate::domain::language::service::LanguageService;
use crate::domain::relations::interface::ReadFile;
use crate::domain::syntax::interface::{Attributes, Properties, Syntax};
use crate::domain::syntax::service::SyntaxService;
use crate::domain::walked_values::{interface::WalkedValues, service::WalkedValuesService};
use crate::inbound::use_cases::project::use_case::ProjectContract;
use crate::inbound::use_cases::walk::service::HtmlVocabularyService;
use crate::inbound::use_cases::walk::use_case::HtmlWalk;
use crate::inbound::use_cases::walk::use_case::WalkPorts;
use crate::outbound::syntax::composition::build_parser;
use crate::outbound::syntax::interface::SyntaxOutboundPort;
use ryo_language::{FixedNamesError, Instruments, LanguageConnection, LanguageRegistration};

/// Readers shared by all relation fills for a linked provider.
#[derive(Debug)]
struct FileReaders<V, W, D> {
    /// Operations on DOM elements.
    view: V,
    /// Writers of HTML document relations.
    values: W,
    /// Reader for recovered parse errors.
    diagnostics: D,
}

impl<V: FileView, W: WalkedValues, D: ryo_language::DiagnosticRows> ReadFile
    for FileReaders<V, W, D>
{
    type View = V;
    type Values = W;
    type Diagnostics = D;

    fn view(&self) -> &V {
        &self.view
    }
    fn values(&self) -> &W {
        &self.values
    }
    fn diagnostics(&self) -> &D {
        &self.diagnostics
    }
}

/// DOM operations selected for file completion and relation reads.
type ProviderView<I, G> = FileViewService<ryo_language::CellsService, I, G>;

/// The HTML worker with its selected parser and file readers.
type ProviderWalk<S, I, V, A = SyntaxService<I>> = HtmlWalk<
    WalkPorts<S, LanguageService<I>, V, HtmlVocabularyService<I, A>>,
    I,
    ryo_language::FillService<
        I,
        ryo_language::CatalogService,
        FileReaders<
            V,
            WalkedValuesService<V, I, A>,
            ryo_language::DiagnosticRowsService<ryo_language::CellsService, I>,
        >,
    >,
>;

/// Choose how to resolve the document base and individual attribute URLs.
fn build_bases<I>(instruments: I) -> impl domain::bases::interface::Bases + Send + Sync
where
    I: Instruments,
{
    domain::bases::service::BasesService::new(
        ryo_language::author::concepts::targets::service::TargetResolutionService::owned(
            instruments.clone(),
        ),
        ryo_language::TargetsService,
        instruments,
    )
}

/// Bind the HTML parser to the document resolver and the provider's source reader.
fn build_syntax<I>(
    instruments: I,
    grammar: impl Attributes + Properties + Send + Sync,
) -> impl SyntaxOutboundPort
where
    I: Instruments,
{
    build_parser(
        instruments.clone(),
        grammar,
        build_bases(instruments.clone()),
        ryo_language::SourceTextService::owned(instruments),
    )
}

/// Build the concrete HTML walk with the selected parser and kit.
fn build_walk<I>(
    instruments: I,
) -> ProviderWalk<impl SyntaxOutboundPort, I, ProviderView<I, SyntaxService<I>>>
where
    I: Instruments,
{
    walk_with(
        instruments.clone(),
        SyntaxService::new(instruments),
        build_syntax,
        std::convert::identity,
    )
}

/// Bind the parser, DOM reader and relation readers to one grammar.
fn walk_with<S, I, V, A>(
    instruments: I,
    grammar: A,
    parser: impl FnOnce(I, A) -> S,
    decorate: impl FnOnce(ProviderView<I, A>) -> V,
) -> ProviderWalk<S, I, V, A>
where
    S: SyntaxOutboundPort,
    I: Instruments,
    V: FileView<Instruments = I> + Clone,
    A: Attributes + Properties + Syntax + Clone,
{
    let syntax = parser(instruments.clone(), grammar.clone());
    let view = decorate(ProviderView::new(
        ryo_language::CellsService,
        instruments.clone(),
        grammar.clone(),
    ));
    let readers = FileReaders {
        view: view.clone(),
        values: WalkedValuesService::new(view.clone(), instruments.clone(), grammar.clone()),
        diagnostics: ryo_language::DiagnosticRowsService::new(
            ryo_language::CellsService,
            instruments.clone(),
        ),
    };
    HtmlWalk {
        fills: ryo_language::FillService::with_readers(
            ryo_language::CatalogService,
            instruments.clone(),
            readers,
        ),
        ports: WalkPorts {
            vocabulary: HtmlVocabularyService::new(instruments.clone(), grammar),
            language: LanguageService::new(instruments.clone()),
            syntax,
            views: view,
        },
        instruments,
    }
}

/// Project dependencies shared by both HTML entry points.
type ProviderProject<I> =
    ProjectContract<I, ryo_language::FilesService<I>, ryo_language::ProjectContextService>;

/// Builds the concrete HTML project reader.
fn build_project<I>(instruments: I) -> ProviderProject<I>
where
    I: Instruments,
{
    ProjectContract::new(
        instruments.clone(),
        ryo_language::FilesService::new(instruments),
        ryo_language::ProjectContextService,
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
