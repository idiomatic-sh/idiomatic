#![cfg_attr(doc, doc = include_str!("../README.md"))]
#![cfg_attr(not(doc), doc = env!("CARGO_PKG_DESCRIPTION"))]

pub(crate) mod inbound;
pub(crate) mod outbound;

mod domain;
mod types;

pub use types::JsonPoint;

use crate::domain::file_view::interface::FileView;
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::JsonWalk;
use crate::domain::relations::interface::ReadFile;
use crate::domain::syntax::{interface::Syntax, service::SyntaxService};
use crate::domain::walked_values::{interface::WalkedValues, service::WalkedValuesService};
use crate::inbound::use_cases::project::use_case::ProjectContract;
use crate::inbound::use_cases::walk::service::JsonVocabularyService;
use crate::inbound::use_cases::walk::use_case::WalkPorts;
use crate::outbound::syntax::factory::jsonc_parser;
use crate::outbound::syntax::interface::SyntaxOutboundPort;
use ryo_language::{FixedNamesError, Instruments, LanguageConnection, LanguageRegistration};

/// Readers shared by all relation fills for a linked provider.
#[derive(Debug)]
struct FileReaders<V, W, D> {
    /// Operations on syntax elements.
    view: V,
    /// Writers of file relations.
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

/// File access selected at the provider root.
type ProviderView<I> = FileViewService<ryo_language::CellsService, I>;
/// Bound walk used by registration, linking and contract tests.
type ProviderWalk<S, I, D, G> = JsonWalk<
    WalkPorts<
        S,
        domain::language::service::LanguageService<I>,
        ProviderView<I>,
        domain::model::service::ModelService<I>,
        JsonVocabularyService<I, G>,
    >,
    I,
    ryo_language::FillService<
        I,
        ryo_language::CatalogService,
        FileReaders<
            ProviderView<I>,
            WalkedValuesService<ProviderView<I>, D, I, G>,
            ryo_language::DiagnosticRowsService<ryo_language::CellsService, I>,
        >,
    >,
>;

/// Wire the walk once for each provider, including parser and relation readers.
fn build_walk<I>(
    instruments: I,
) -> ProviderWalk<impl SyntaxOutboundPort<I>, I, ryo_language::DecodedService, SyntaxService<I>>
where
    I: Instruments,
{
    walk_with(
        instruments.clone(),
        ryo_language::DecodedService,
        SyntaxService::new(instruments),
    )
}

/// Bind the selected decoder for object members and array elements.
fn walk_with<I, D, G>(
    instruments: I,
    decode: D,
    grammar: G,
) -> ProviderWalk<impl SyntaxOutboundPort<I>, I, D, G>
where
    I: Instruments,
    D: ryo_language::Decoded,
    G: Syntax + Clone + Send + Sync + 'static,
{
    let view = FileViewService::new(ryo_language::CellsService, instruments.clone());
    let readers = FileReaders {
        view: view.clone(),
        values: WalkedValuesService::new(
            view.clone(),
            decode,
            instruments.clone(),
            grammar.clone(),
        ),
        diagnostics: ryo_language::DiagnosticRowsService::new(
            ryo_language::CellsService,
            instruments.clone(),
        ),
    };
    JsonWalk {
        fills: ryo_language::FillService::with_readers(
            ryo_language::CatalogService,
            instruments.clone(),
            readers,
        ),
        ports: WalkPorts {
            vocabulary: JsonVocabularyService::new(instruments.clone(), grammar.clone()),
            language: domain::language::service::LanguageService::new(instruments.clone()),
            model: domain::model::service::ModelService::new(instruments.clone()),
            syntax: jsonc_parser(
                instruments.clone(),
                view.clone(),
                ryo_language::SourceTextService::owned(instruments.clone()),
                grammar,
            ),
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

/// The JSON language, composed over its syntax port: what an edge links to read JSON and JSONC.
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

/// Registers the JSON language's concrete walk and project reader with `registrar`.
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
