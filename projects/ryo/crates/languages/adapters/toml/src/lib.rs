#![cfg_attr(doc, doc = include_str!("../README.md"))]
#![cfg_attr(not(doc), doc = env!("CARGO_PKG_DESCRIPTION"))]

pub(crate) mod inbound;
pub(crate) mod outbound;

mod domain;
mod types;

use crate::domain::documents::{interface::Documents, service::DocumentsService};
use crate::domain::file_view::interface::FileView;
use crate::domain::file_view::service::FileViewService;
use crate::domain::key_slots::service::KeySlotsService;
use crate::domain::model::service::ModelService;
use crate::domain::relations::interface::ReadFile;
use crate::domain::syntax::{
    interface::{Syntax, Values, Vocabulary},
    service::SyntaxService,
};
use crate::domain::walked_documents::{
    interface::WalkedDocuments, service::WalkedDocumentsService,
};
use crate::domain::walked_values::{interface::WalkedValues, service::WalkedValuesService};
use crate::inbound::use_cases::project::use_case::ProjectContract;
use crate::inbound::use_cases::walk::use_case::WalkPorts;
use crate::inbound::use_cases::walk::{service::TomlVocabularyService, use_case::TomlWalk};
use crate::outbound::syntax::adapters::toml_parser::{
    walk::service::WalkService, writer::service::WriterService,
};
use crate::outbound::syntax::factory::toml_parser;
use crate::outbound::syntax::interface::SyntaxPort;
use ryo_language::DiagnosticRows;
use ryo_language::{FixedNamesError, Instruments, LanguageConnection, LanguageRegistration};

/// TOML readers selected for this provider.
struct FileReaders<V, D, W, E> {
    /// Syntax and cell access.
    view: V,
    /// Cached model.
    documents: D,
    /// Value projection.
    values: W,
    /// Diagnostic projection.
    diagnostics: E,
}
impl<V: FileView, D: WalkedDocuments, W: WalkedValues, E: DiagnosticRows> ReadFile
    for FileReaders<V, D, W, E>
{
    type View = V;
    type Documents = D;
    type Values = W;
    type Diagnostics = E;
    fn view(&self) -> &V {
        &self.view
    }
    fn documents(&self) -> &D {
        &self.documents
    }
    fn values(&self) -> &W {
        &self.values
    }
    fn diagnostics(&self) -> &E {
        &self.diagnostics
    }
}

/// One encoder for syntax and diagnostic identifiers.
type ProviderView<I> = FileViewService<I, ryo_language::CellsService>;
/// Shared model storage policy.
type ProviderModel<I> = ModelService<I, KeySlotsService<I>>;
/// Walk assembled at the TOML provider root.
type ProviderWalk<I, S, V, D, E, G> = TomlWalk<
    I,
    WalkPorts<
        S,
        domain::language::service::LanguageService<I>,
        V,
        ProviderModel<I>,
        ryo_language::FillService<
            I,
            ryo_language::CatalogService,
            FileReaders<
                V,
                WalkedDocumentsService<I, V, D, KeySlotsService<I>, ProviderModel<I>, G>,
                WalkedValuesService<I, V, G>,
                E,
            >,
        >,
        TomlVocabularyService<I, G>,
    >,
>;
/// Concrete document traversal and diagnostic projection for both entry points.
type BoundWalk<I, S> = ProviderWalk<
    I,
    S,
    ProviderView<I>,
    DocumentsService<I, ProviderView<I>>,
    ryo_language::DiagnosticRowsService<ryo_language::CellsService, I>,
    SyntaxService<I>,
>;

/// Select the TOML parser and readers for both linking and registration.
fn build_walk<I>(instruments: I) -> BoundWalk<I, impl SyntaxPort<I>>
where
    I: Instruments,
{
    let cells = ryo_language::CellsService;
    let view = FileViewService::new(instruments.clone(), cells);
    let diagnostics = ryo_language::DiagnosticRowsService::new(cells, instruments.clone());
    let documents = DocumentsService::new(instruments.clone(), view.clone());
    let grammar = SyntaxService::new(instruments.clone());
    let syntax = build_parser(instruments.clone(), view.clone(), grammar.clone());
    compose_walk(instruments, view, documents, syntax, diagnostics, grammar)
}

/// Bind both parser passes to the same grammar and kit as the file readers.
fn build_parser<I>(
    instruments: I,
    recorder: impl FileView + Send + Sync + 'static,
    grammar: impl Syntax + Send + Sync + 'static,
) -> impl SyntaxPort<I>
where
    I: Instruments,
{
    let walk = WalkService::new(instruments.clone(), recorder, grammar);
    let source = ryo_language::SourceTextService::owned(instruments.clone());
    toml_parser(
        instruments.clone(),
        WriterService::new(instruments, source, walk),
    )
}

/// Bind the selected readers and parser to one provider. The parser and documents
/// use the same view as the relations, and diagnostics use its cell encoder.
fn compose_walk<I, V, D, S, E, G>(
    instruments: I,
    view: V,
    documents: D,
    syntax: S,
    diagnostics: E,
    grammar: G,
) -> ProviderWalk<I, S, V, D, E, G>
where
    I: Instruments,
    V: FileView<Instruments = I> + Clone + Send + Sync + 'static,
    D: Documents + Send + Sync + 'static,
    S: SyntaxPort<I> + 'static,
    G: Values + Vocabulary + Clone + Send + Sync + 'static,
    E: DiagnosticRows + Send + Sync + 'static,
{
    let slots = KeySlotsService::new(instruments.clone());
    let model = ModelService::new(instruments.clone(), slots.clone());
    let readers = FileReaders {
        view: view.clone(),
        documents: WalkedDocumentsService::new(
            instruments.clone(),
            grammar.clone(),
            view.clone(),
            documents,
            slots,
            model.clone(),
        ),
        values: WalkedValuesService::new(instruments.clone(), grammar.clone(), view.clone()),
        diagnostics,
    };
    TomlWalk::new(
        instruments.clone(),
        WalkPorts {
            fills: ryo_language::FillService::with_readers(
                ryo_language::CatalogService,
                instruments.clone(),
                readers,
            ),
            vocabulary: TomlVocabularyService::new(instruments.clone(), grammar),
            language: domain::language::service::LanguageService::new(instruments),
            syntax,
            view,
            model,
        },
    )
}

/// Project ports shared by linking and registration.
type ProviderProject<I> =
    ProjectContract<I, ryo_language::FilesService<I>, ryo_language::ProjectContextService>;

/// Bind the project use case for both linking and registration.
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

/// The TOML language, composed over its syntax port: what an edge links to read TOML.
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

/// Registers the TOML language's concrete walk and project reader with `registrar`.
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
