#![cfg_attr(doc, doc = include_str!("../README.md"))]
#![cfg_attr(not(doc), doc = env!("CARGO_PKG_DESCRIPTION"))]

pub(crate) mod inbound;
pub(crate) mod outbound;

mod domain;
mod types;

use domain::grammar::service::GrammarService;
use domain::pieces::service::PiecesService;
use domain::tree_shapes::interface::TreeShapes;
pub use types::GoPoint;

use crate::domain::fact_notes::service::FactNotesService;
use crate::domain::field_classification::{
    interface::FieldClassification, service::FieldClassificationService,
};
use crate::domain::file_view::interface::FileView as _;
use crate::domain::file_view::service::FileViewService;
use crate::domain::file_view::types::GoWalk;
use crate::domain::roles::service::RolesService;
use crate::domain::siblings::service::SiblingsService;
use crate::inbound::use_cases::project::use_case::{ProjectContract, ProjectPorts};
use crate::inbound::use_cases::walk::use_case::WalkNotes;
use crate::inbound::use_cases::walk::use_case::WalkPorts;
use crate::outbound::manifest_reading::factory::gomod;
use crate::outbound::manifest_reading::interface::ManifestReadingPort;
use crate::outbound::notes::factory::postcard;
use crate::outbound::notes::interface::NotesPort;
use crate::outbound::syntax::factory::tree_sitter_go;
use domain::links::{interface::Links as _, service::LinksService};
use domain::modules::{interface::Modules as _, service::ModulesService};
use ryo_language::{FixedNamesError, Instruments, LanguageConnection, LanguageRegistration};

/// Production project environment wiring Go's manifest reader and notes codec.
#[derive(Debug)]
struct GoProjectPorts<M, N, F> {
    /// Classifier for project files.
    files: F,
    /// Go manifest parser (`go.mod` / `go.work`).
    manifest: M,
    /// Per-file note codec (`postcard`).
    notes: N,
}

impl<M, N, F> ProjectPorts for GoProjectPorts<M, N, F>
where
    F: ryo_language::Files + Send + Sync,
    M: ManifestReadingPort,
    N: NotesPort,
{
    type Files = F;
    fn files(&self) -> &F {
        &self.files
    }
    type Manifest = M;
    type Notes = N;

    fn manifest(&self) -> &Self::Manifest {
        &self.manifest
    }

    fn notes(&self) -> &Self::Notes {
        &self.notes
    }
}

/// Compose all projections once. Each file shares the same grammar and piece writers.
fn build_shapes<I>(instruments: I) -> impl TreeShapes + Send + Sync
where
    I: Instruments,
{
    let grammar = GrammarService::new(instruments.clone());
    let pieces = PiecesService::new(instruments.clone());
    let declarations = domain::declarations::service::DeclarationsService::new(
        instruments.clone(),
        grammar.clone(),
        pieces.clone(),
    );
    let expressions = domain::expressions::service::ExpressionsService::new(
        instruments.clone(),
        grammar.clone(),
        pieces.clone(),
        declarations.clone(),
    );
    let statements = domain::statements::service::StatementsService::new(
        instruments.clone(),
        grammar.clone(),
        pieces.clone(),
    );
    domain::tree_shapes::service::TreeShapesService::new(
        instruments,
        grammar,
        pieces,
        declarations,
        expressions,
        statements,
    )
}

/// Construct the field classifier and its value-declaration reader over the same sibling rules.
fn build_fields<I>(instruments: I) -> impl FieldClassification + Send + Sync
where
    I: Instruments,
{
    let siblings = SiblingsService::new(instruments.clone());
    let writer: <RolesService as domain::roles::interface::Roles>::Writer<I> =
        domain::roles::types::RoleClassifier {
            instruments: instruments.clone(),
        };
    FieldClassificationService::new(instruments, siblings, writer)
}

/// Walk implementation selected by the Go composition root.
type ProviderWalk<I, S, N, F> = GoWalk<
    WalkPorts<
        S,
        N,
        I,
        F,
        domain::language::service::LanguageService<I>,
        domain::modfile::service::ModfileService<I>,
        domain::file_view::types::FileViews<I>,
        FactNotesService<I, domain::go_names::service::GoNamesService>,
        ryo_language::FillService<
            I,
            ryo_language::CatalogService,
            ryo_language::DiagnosticRowsService<ryo_language::CellsService, I>,
        >,
    >,
>;

/// Builds the concrete Go walk wired with its parser, notes codec, and measuring kit.
fn build_walk<I>(
    instruments: I,
) -> ProviderWalk<
    I,
    impl outbound::syntax::interface::SyntaxPort,
    impl NotesPort,
    impl FieldClassification + Send + Sync,
>
where
    I: Instruments,
{
    GoWalk {
        ports: WalkPorts {
            fills: ryo_language::FillService::with_readers(
                ryo_language::CatalogService,
                instruments.clone(),
                ryo_language::DiagnosticRowsService::new(
                    ryo_language::CellsService,
                    instruments.clone(),
                ),
            ),
            fields: build_fields(instruments.clone()),
            language: domain::language::service::LanguageService::new(instruments.clone()),
            modfile: domain::modfile::service::ModfileService::new(instruments.clone()),
            views: FileViewService.opener(instruments.clone()),
            syntax: tree_sitter_go(
                instruments.clone(),
                ryo_language::SourceTextService::owned(instruments.clone()),
                GrammarService::new(instruments.clone()),
                build_shapes(instruments.clone()),
                PiecesService::new(instruments.clone()),
            ),
            notes: WalkNotes {
                facts: FactNotesService::new(
                    instruments.clone(),
                    domain::go_names::service::GoNamesService,
                ),
                codec: postcard(instruments.clone()),
            },
            instruments,
        },
    }
}

/// The Go project implementation selected by this composition root.
type GoProject<P, I> = ProjectContract<
    P,
    I,
    domain::manifests::service::ManifestsService<I>,
    domain::links::types::LinkResolver<I, LinksService>,
    domain::modules::types::ModuleAssembler<I>,
    ModulesService,
    ryo_language::ProjectContextService,
>;

/// Compose the domain readers over the requested outbound ports.
fn project_over<I, P>(instruments: I, ports: P) -> GoProject<P, I>
where
    I: Instruments,
    P: ProjectPorts,
{
    ProjectContract::new(
        instruments.clone(),
        domain::manifests::service::ManifestsService::new(instruments.clone()),
        LinksService.resolver(instruments.clone()),
        ModulesService.assembler(instruments),
        ModulesService,
        ryo_language::ProjectContextService,
        ports,
    )
}

/// Builds the concrete Go project reader wired with its manifest reader and notes codec.
fn build_project<I>(instruments: I) -> GoProject<impl ProjectPorts, I>
where
    I: Instruments,
{
    project_over(
        instruments.clone(),
        GoProjectPorts {
            files: ryo_language::FilesService::new(instruments.clone()),
            manifest: gomod(
                instruments.clone(),
                domain::literals::service::LiteralsService,
            ),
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
