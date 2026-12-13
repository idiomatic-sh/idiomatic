#![cfg_attr(doc, doc = include_str!("../README.md"))]
#![cfg_attr(not(doc), doc = env!("CARGO_PKG_DESCRIPTION"))]

pub(crate) mod inbound;
pub(crate) mod outbound;

mod domain;
mod types;

use crate::domain::documents::{
    interface::{Documents, VisitDocument},
    service::DocumentsService,
};
use crate::domain::file_view::interface::{FileView, OpenFile};
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::TomlScratch;
use crate::domain::file_view::types::TomlWalk;
use crate::domain::key_slots::service::KeySlotsService;
use crate::domain::model::service::ModelService;
use crate::domain::relations::interface::ReadFile;
use crate::domain::walked_documents::{
    interface::WalkedDocuments, service::WalkedDocumentsService,
};
use crate::domain::walked_values::{interface::WalkedValues, service::WalkedValuesService};
use crate::inbound::use_cases::project::use_case::ProjectContract;
use crate::inbound::use_cases::walk::use_case::WalkPorts;
use crate::outbound::syntax::factory::toml_parser;
use crate::outbound::syntax::interface::SyntaxPort;
use ryo_language::DiagnosticRows;
use ryo_language::walk::interface::WalkUseCase;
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

/// Select the TOML parser and readers for both linking and registration.
fn build_walk<I>(instruments: I) -> impl WalkUseCase<Instruments = I, Scratch = TomlScratch>
where
    I: Instruments,
{
    let view = FileViewService::new(instruments.clone(), ryo_language::CellsService);
    let documents = DocumentsService::new(instruments.clone(), view.clone());
    let syntax = toml_parser(
        instruments.clone(),
        view.clone(),
        ryo_language::SourceTextService::owned(instruments.clone()),
    );
    compose_walk(instruments, view, documents, syntax)
}

/// Bind the selected readers and parser to one provider.
fn compose_walk<I, V, D, S>(
    instruments: I,
    view: V,
    documents: D,
    syntax: S,
) -> impl WalkUseCase<Instruments = I, Scratch = TomlScratch>
where
    I: Instruments,
    V: FileView + OpenFile<I> + Clone + Send + Sync + 'static,
    D: Documents + VisitDocument + Send + Sync + 'static,
    S: SyntaxPort<I> + 'static,
{
    let slots = KeySlotsService::new(instruments.clone());
    let model = ModelService::new(instruments.clone(), slots.clone());
    let readers = FileReaders {
        view: view.clone(),
        documents: WalkedDocumentsService::new(
            instruments.clone(),
            view.clone(),
            documents,
            slots,
            model.clone(),
        ),
        values: WalkedValuesService::new(instruments.clone(), view.clone()),
        diagnostics: ryo_language::DiagnosticRowsService::new(
            ryo_language::CellsService,
            instruments.clone(),
        ),
    };
    TomlWalk {
        fills: ryo_language::FillService::with_readers(
            ryo_language::CatalogService,
            instruments.clone(),
            readers,
        ),
        ports: WalkPorts {
            language: domain::language::service::LanguageService::new(instruments.clone()),
            syntax,
            view,
            model,
        },
        instruments,
    }
}

/// Bind the project use case for both linking and registration.
fn build_project<I>(
    instruments: I,
) -> impl ryo_language::project::interface::ProjectUseCase<
    Derived = (),
    PerFile = ryo_language::NoPerFileProject,
>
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
