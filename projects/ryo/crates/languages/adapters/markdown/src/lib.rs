#![cfg_attr(doc, doc = include_str!("../README.md"))]
#![cfg_attr(not(doc), doc = env!("CARGO_PKG_DESCRIPTION"))]

pub(crate) mod inbound;
pub(crate) mod outbound;

mod domain;
mod types;

use crate::domain::file_view::interface::FileView;
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::MarkdownWalk;
use crate::domain::inline_prose::service::InlineProseService;
use crate::domain::labels::{interface::Labels, service::LabelsService};
use crate::domain::model::{interface::Model, service::ModelService};
use crate::domain::relations::interface::ReadFile;
use crate::domain::syntax::{interface::Syntax, service::SyntaxService};
use crate::domain::walked_model::{interface::WalkedModel, service::WalkedModelService};
use crate::domain::walked_prose::{interface::WalkedProse, service::WalkedProseService};
use crate::inbound::use_cases::project::use_case::ProjectContract;
use crate::inbound::use_cases::walk::service::MarkdownVocabularyService;
use crate::inbound::use_cases::walk::use_case::WalkPorts;
use crate::outbound::syntax::factory::pulldown_cmark;
use crate::outbound::syntax::interface::SyntaxOutboundPort;
use ryo_language::{
    DiagnosticRows, FixedNamesError, Instruments, LanguageConnection, LanguageRegistration,
};

/// The statically bound readers shared by relation items.
struct FileReaders<V, S, M, P, D> {
    /// Syntax and row operations.
    view: V,
    /// Section cache and semantic ownership.
    sections: S,
    /// Scope enumeration.
    scopes: M,
    /// Text and definition extraction.
    prose: P,
    /// Parser errors.
    diagnostics: D,
}

impl<V: FileView, S: WalkedModel, M: Model, P: WalkedProse, D: DiagnosticRows> ReadFile
    for FileReaders<V, S, M, P, D>
{
    type View = V;
    type Sections = S;
    type Scopes = M;
    type Prose = P;
    type Diagnostics = D;

    fn view(&self) -> &V {
        &self.view
    }
    fn sections(&self) -> &S {
        &self.sections
    }
    fn scopes(&self) -> &M {
        &self.scopes
    }
    fn prose(&self) -> &P {
        &self.prose
    }
    fn diagnostics(&self) -> &D {
        &self.diagnostics
    }
}

/// The provider's syntax reader, shared by the parser and the relation readers.
type ProviderView<I> = FileViewService<I, ryo_language::CellsService, ryo_language::TargetsService>;

/// Composition of the Markdown walk and the readers dispatched by its fillers.
type ProviderWalk<S, I, L, G> = MarkdownWalk<
    WalkPorts<
        S,
        domain::language::service::LanguageService<I>,
        ProviderView<I>,
        MarkdownVocabularyService<I, G>,
    >,
    I,
    ryo_language::FillService<
        I,
        ryo_language::CatalogService,
        FileReaders<
            ProviderView<I>,
            WalkedModelService<I, ProviderView<I>>,
            ModelService<I>,
            WalkedProseService<
                I,
                ProviderView<I>,
                WalkedModelService<I, ProviderView<I>>,
                InlineProseService<I, ProviderView<I>>,
                L,
            >,
            ryo_language::DiagnosticRowsService<ryo_language::CellsService, I>,
        >,
    >,
>;

/// Select the same Markdown readers for linking and registration.
fn build_walk<I>(
    instruments: I,
) -> ProviderWalk<impl SyntaxOutboundPort<I>, I, LabelsService<I>, SyntaxService<I>>
where
    I: Instruments,
{
    bind_walk(
        instruments.clone(),
        LabelsService::new(instruments.clone()),
        SyntaxService::new(instruments),
    )
}

/// Wire the parser and all dependent relation readers to one kit.
fn bind_walk<I, L, G>(
    instruments: I,
    labels: L,
    grammar: G,
) -> ProviderWalk<impl SyntaxOutboundPort<I>, I, L, G>
where
    I: Instruments,
    L: Labels + Send + Sync + 'static,
    G: Syntax + Clone + Send + Sync + 'static,
{
    let view = FileViewService::new(
        instruments.clone(),
        ryo_language::CellsService,
        ryo_language::TargetsService,
    );
    let sections = WalkedModelService::new(instruments.clone(), view.clone());
    let readers = FileReaders {
        view: view.clone(),
        prose: WalkedProseService::new(
            instruments.clone(),
            view.clone(),
            sections.clone(),
            InlineProseService::new(instruments.clone(), view.clone()),
            labels,
        ),
        sections,
        scopes: ModelService::new(instruments.clone()),
        diagnostics: ryo_language::DiagnosticRowsService::new(
            ryo_language::CellsService,
            instruments.clone(),
        ),
    };
    MarkdownWalk {
        fills: ryo_language::FillService::with_readers(
            ryo_language::CatalogService,
            instruments.clone(),
            readers,
        ),
        ports: WalkPorts {
            vocabulary: MarkdownVocabularyService::new(instruments.clone(), grammar.clone()),
            language: domain::language::service::LanguageService::new(instruments.clone()),
            syntax: pulldown_cmark(
                instruments.clone(),
                view.clone(),
                ryo_language::SourceTextService::owned(instruments.clone()),
                grammar,
            ),
            views: view,
        },
        instruments,
    }
}

/// Bind the project use case for both linking and registration.
fn build_project<I>(
    instruments: I,
) -> ProjectContract<I, ryo_language::FilesService<I>, ryo_language::ProjectContextService>
where
    I: Instruments,
{
    ProjectContract::new(
        instruments.clone(),
        ryo_language::FilesService::new(instruments),
        ryo_language::ProjectContextService,
    )
}

/// The Markdown language, composed over its syntax port: what an edge links to read Markdown.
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

/// Registers the Markdown language's concrete walk and project reader with `registrar`.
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
