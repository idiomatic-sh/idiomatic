#![cfg_attr(doc, doc = include_str!("../README.md"))]
#![cfg_attr(not(doc), doc = env!("CARGO_PKG_DESCRIPTION"))]

pub(crate) mod inbound;
pub(crate) mod outbound;

mod domain;
mod types;

use crate::domain::file_view::interface::FileView;
use crate::domain::file_view::service::FileViewService;
use crate::domain::nodes::service::NodesService;
use crate::domain::relations::interface::ReadFile;
use crate::domain::syntax::interface::{Declarations, Syntax};
use crate::domain::syntax::service::SyntaxService;
use crate::domain::tokens::service::TokensService;
use crate::domain::walked_targets::{interface::WalkedTargets, service::WalkedTargetsService};
use crate::inbound::use_cases::project::use_case::ProjectContract;
use crate::inbound::use_cases::walk::service::CssVocabularyService;
use crate::inbound::use_cases::walk::use_case::CssWalk;
use crate::inbound::use_cases::walk::use_case::WalkPorts;
use crate::outbound::syntax::composition::build_parser;
use crate::outbound::syntax::interface::SyntaxOutboundPort;
use ryo_language::{FixedNamesError, Instruments, LanguageConnection, LanguageRegistration};

/// Readers shared by all relation fills for a linked provider.
#[derive(Debug)]
struct FileReaders<V, W, D> {
    /// Operations on syntax elements.
    view: V,
    /// Writers of file relations.
    targets: W,
    /// Reader for recovered parse errors.
    diagnostics: D,
}

impl<V: FileView, W: WalkedTargets, D: ryo_language::DiagnosticRows> ReadFile
    for FileReaders<V, W, D>
{
    type View = V;
    type Targets = W;
    type Diagnostics = D;

    fn view(&self) -> &V {
        &self.view
    }
    fn targets(&self) -> &W {
        &self.targets
    }
    fn diagnostics(&self) -> &D {
        &self.diagnostics
    }
}

/// File access selected at the provider root.
type ProviderView<I> = FileViewService<ryo_language::CellsService, I>;
/// Target resolution shared by the stylesheet writer and relation readers.
type ProviderTargets<V, I, T> = WalkedTargetsService<
    V,
    NodesService<V, I>,
    TokensService<V, I>,
    T,
    ryo_language::TermsService,
    I,
>;
/// Bound walk used by registration, linking and contract tests.
type ProviderWalk<S, I, V, T = ryo_language::TargetsService, G = SyntaxService<I>> = CssWalk<
    WalkPorts<S, domain::language::service::LanguageService<I>, V, CssVocabularyService<I, G>>,
    I,
    ryo_language::FillService<
        I,
        ryo_language::CatalogService,
        FileReaders<
            V,
            ProviderTargets<V, I, T>,
            ryo_language::DiagnosticRowsService<ryo_language::CellsService, I>,
        >,
    >,
>;

/// Wire the walk once for each provider, including parser and relation readers.
fn build_walk<I>(instruments: I) -> ProviderWalk<impl SyntaxOutboundPort<I>, I, ProviderView<I>>
where
    I: Instruments,
{
    walk_with(
        instruments.clone(),
        ryo_language::TargetsService,
        ryo_language::SourceTextService::owned(instruments.clone()),
        SyntaxService::new(instruments),
        build_parser,
    )
}

/// Share the selected URL policy between parser callbacks and relation readers.
fn walk_with<I, T, S, G, P>(
    instruments: I,
    policy: T,
    source: S,
    grammar: G,
    parser: impl FnOnce(I, ProviderView<I>, ProviderTargets<ProviderView<I>, I, T>, S, G) -> P,
) -> ProviderWalk<P, I, ProviderView<I>, T, G>
where
    P: SyntaxOutboundPort<I>,
    I: Instruments,
    G: Syntax + Declarations + Clone + Send + Sync + 'static,
    S: ryo_language::Trees + Send + Sync + 'static,
    T: ryo_language::Targets + Clone + Send + Sync + 'static,
{
    let cells = ryo_language::CellsService;
    let view = FileViewService::new(cells, instruments.clone());
    let targets = WalkedTargetsService::new(
        view.clone(),
        NodesService::new(view.clone(), instruments.clone()),
        TokensService::new(view.clone(), instruments.clone()),
        policy,
        ryo_language::TermsService,
        instruments.clone(),
    );
    let readers = FileReaders {
        view: view.clone(),
        targets: targets.clone(),
        diagnostics: ryo_language::DiagnosticRowsService::new(cells, instruments.clone()),
    };
    CssWalk {
        fills: ryo_language::FillService::with_readers(
            ryo_language::CatalogService,
            instruments.clone(),
            readers,
        ),
        ports: WalkPorts {
            vocabulary: CssVocabularyService::new(instruments.clone(), grammar.clone()),
            language: domain::language::service::LanguageService::new(instruments.clone()),
            syntax: parser(instruments.clone(), view.clone(), targets, source, grammar),
            opener: view,
        },
        instruments,
    }
}

/// Bind the project use case for both linking and registration.
fn build_project<I>(instruments: I) -> ProjectContract<I, ryo_language::FilesService<I>>
where
    I: Instruments,
{
    ProjectContract::new(
        instruments.clone(),
        ryo_language::FilesService::new(instruments),
    )
}

/// The CSS language, composed over its syntax port: what an edge links to read CSS.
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

/// Registers the CSS language's concrete walk and project reader with `registrar`.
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
