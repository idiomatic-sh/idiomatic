#![cfg_attr(doc, doc = include_str!("../README.md"))]
#![cfg_attr(not(doc), doc = env!("CARGO_PKG_DESCRIPTION"))]

pub(crate) mod inbound;
pub(crate) mod outbound;

mod domain;
mod types;

use domain::pieces::interface::Pieces as _;
pub use types::GoPoint;

use crate::domain::fact_notes::service::FactNotesService;
use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::GoWalk;
use crate::domain::roles::{interface::Roles as _, service::RolesService};
use crate::inbound::use_cases::project::use_case::{ProjectContract, ProjectPorts};
use crate::inbound::use_cases::walk::use_case::WalkNotes;
use crate::inbound::use_cases::walk::use_case::WalkPorts;
use crate::outbound::manifest_reading::factory::gomod;
use crate::outbound::manifest_reading::interface::ManifestReadingPort;
use crate::outbound::notes::factory::postcard;
use crate::outbound::notes::interface::NotesPort;
use crate::outbound::syntax::factory::tree_sitter_go;
use crate::outbound::syntax::interface::SyntaxPort;
use domain::links::{interface::Links as _, service::LinksService};
use domain::modules::{interface::Modules as _, service::ModulesService};
use ryo_language::{FixedNamesError, Instruments, LanguageConnection, LanguageRegistration};

/// Production project environment wiring Go's manifest reader and notes codec.
#[derive(Debug)]
struct GoProjectPorts<M, N> {
    /// Go manifest parser (`go.mod` / `go.work`).
    manifest: M,
    /// Per-file note codec (`postcard`).
    notes: N,
}

impl<M, N> ProjectPorts for GoProjectPorts<M, N>
where
    M: ManifestReadingPort,
    N: NotesPort,
{
    type Manifest = M;
    type Notes = N;

    fn manifest(&self) -> &Self::Manifest {
        &self.manifest
    }

    fn notes(&self) -> &Self::Notes {
        &self.notes
    }
}

/// Builds the concrete Go walk wired with its parser, notes codec, and measuring kit.
fn build_walk<I>(
    instruments: I,
) -> GoWalk<
    WalkPorts<
        impl SyntaxPort,
        impl NotesPort,
        I,
        impl ryo_language::walk::interface::LanguageServicePort + Send + Sync + 'static,
    >,
>
where
    I: Instruments,
{
    GoWalk {
        ports: WalkPorts {
            fields: RolesService.classifier(instruments.clone()),
            language: domain::language::factory::new(instruments.clone()),
            modfile: domain::modfile::service::ModfileService::new(instruments.clone()),
            views: FileViewService.opener(instruments.clone()),
            syntax: tree_sitter_go(
                instruments.clone(),
                ryo_language::SourceTextService::owned(instruments.clone()),
                domain::tree_shapes::service::TreeShapesService::new(instruments.clone()),
                domain::pieces::service::PiecesService.arranger(instruments.clone()),
            ),
            notes: WalkNotes {
                facts: FactNotesService::new(instruments.clone()),
                codec: postcard(instruments.clone()),
            },
            instruments,
        },
    }
}

/// Builds the concrete Go project reader wired with its manifest reader and notes codec.
fn build_project<I>(
    instruments: I,
) -> ProjectContract<impl ProjectPorts, I, impl ryo_language::Files + Send + Sync>
where
    I: Instruments,
{
    ProjectContract::new(
        instruments.clone(),
        ryo_language::author::concepts::files::factory::new(instruments.clone()),
        domain::manifests::service::ManifestsService::new(instruments.clone()),
        LinksService.resolver(instruments.clone()),
        ModulesService.assembler(instruments.clone()),
        GoProjectPorts {
            manifest: gomod(instruments.clone()),
            notes: postcard(instruments),
        },
    )
}

/// The Go language, composed over its ports: what an edge links to read Go.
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
        manifests: inbound::use_cases::project::use_case::GoManifests,
        dictionaries: ryo_language::DictionaryFactory::new(instruments.clone()),
        instruments: instruments,
    )
}

/// Registers the Go language's concrete walk and project reader with `registrar`.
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
        manifests: inbound::use_cases::project::use_case::GoManifests,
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
