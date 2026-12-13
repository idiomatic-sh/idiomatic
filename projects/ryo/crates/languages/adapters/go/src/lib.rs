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
use crate::domain::relations::interface::FileReaders;
use crate::domain::roles::interface::Roles;
use domain::assignments::service::AssignmentsService;
use domain::constraints::service::ConstraintsService;
use domain::definitions::service::DefinitionsService;
use domain::go_names::service::GoNamesService;
use domain::literals::service::LiteralsService;
use domain::scopes::service::ScopesService;
use domain::signatures::service::SignaturesService;
use domain::slots::service::SlotsService;
use domain::specs::service::SpecsService;
use ryo_language::SymbolTable as _;

use crate::domain::file_view::service::FileViewService;
use crate::domain::roles::service::RolesService;
use crate::domain::siblings::service::SiblingsService;
use crate::inbound::use_cases::project::use_case::{ProjectContract, ProjectPorts};
use crate::inbound::use_cases::walk::service::WalkService;
use crate::inbound::use_cases::walk::use_case::WalkNotes;
use crate::inbound::use_cases::walk::use_case::WalkPorts;
use crate::outbound::manifest_reading::factory::gomod;
use crate::outbound::manifest_reading::interface::ManifestReadingPort;
use crate::outbound::notes::factory::postcard;
use crate::outbound::notes::interface::NotesPort;
use crate::outbound::syntax::factory::tree_sitter_go;
use domain::links::service::LinksService;
use domain::modules::service::ModulesService;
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
    let writer: <RolesService as Roles>::Writer<I> = domain::roles::types::RoleClassifier {
        instruments: instruments.clone(),
    };
    FieldClassificationService::new(instruments, siblings, writer)
}

/// Build all walk readers over the same literal decoder.
fn build_walk<I>(instruments: I) -> impl ryo_language::walk::interface::WalkUseCase<Instruments = I>
where
    I: Instruments,
{
    walk_over(instruments.clone(), LiteralsService::new(instruments))
}

/// Bind the literal reader for syntax facts and project notes.
fn walk_over<I, L>(
    instruments: I,
    literals: L,
) -> impl ryo_language::walk::interface::WalkUseCase<Instruments = I>
where
    I: Instruments,
    L: domain::literals::interface::Literals + Clone + Send + Sync + 'static,
{
    let readers = build_readers(instruments.clone(), literals);
    let views = readers.views.clone();
    let roles = readers.roles;
    let names = readers.names.clone();
    WalkService::new(
        instruments.clone(),
        WalkPorts {
            roles,
            fills: ryo_language::FillService::with_readers(
                ryo_language::CatalogService,
                instruments.clone(),
                readers,
            ),
            fields: build_fields(instruments.clone()),
            language: domain::language::service::LanguageService::new(instruments.clone()),
            modfile: domain::modfile::service::ModfileService::new(instruments.clone()),
            views,
            syntax: tree_sitter_go(
                instruments.clone(),
                ryo_language::SourceTextService::owned(instruments.clone()),
                GrammarService::new(instruments.clone()),
                build_shapes(instruments.clone()),
                PiecesService::new(instruments.clone()),
            ),
            notes: WalkNotes {
                facts: FactNotesService::new(instruments.clone(), names),
                codec: postcard(instruments.clone()),
            },
            vocabulary: domain::syntax::service::SyntaxService::new(instruments),
        },
    )
}

/// Linked name policy.
type Names<I, L> =
    GoNamesService<I, ScopesService<I, ryo_language::CellsService>, L, ryo_language::TermsService>;
/// Linked declaration readers.
type BoundDefinitions<I, L> = DefinitionsService<
    I,
    AssignmentsService<I, Names<I, L>, ScopesService<I, ryo_language::CellsService>>,
    Names<I, L>,
    RolesService,
    ScopesService<I, ryo_language::CellsService>,
    SignaturesService<I, Names<I, L>, ryo_language::CellsService>,
    SpecsService<I, Names<I, L>, ryo_language::CellsService>,
>;
/// Linked identifier readers.
type BoundSlots<I, L> = SlotsService<
    I,
    BoundDefinitions<I, L>,
    Names<I, L>,
    ScopesService<I, ryo_language::CellsService>,
>;
/// Production relation catalog.
type BoundReaders<I, L> = FileReaders<
    FileViewService<I, ryo_language::CellsService>,
    BoundDefinitions<I, L>,
    Names<I, L>,
    BoundSlots<I, L>,
    SpecsService<I, Names<I, L>, ryo_language::CellsService>,
    RolesService,
    SignaturesService<I, Names<I, L>, ryo_language::CellsService>,
    ScopesService<I, ryo_language::CellsService>,
    ConstraintsService<I>,
    ModulesService<I, L>,
    ryo_language::DiagnosticRowsService<ryo_language::CellsService, I>,
>;
/// Compose file readers once and share their selected leaves with the walk.
fn build_readers<I, L>(instruments: I, literals: L) -> BoundReaders<I, L>
where
    I: Instruments,
    L: domain::literals::interface::Literals + Clone + Send + Sync + 'static,
{
    let views = FileViewService::new(instruments.clone(), ryo_language::CellsService);
    let scopes = ScopesService::new(ryo_language::CellsService, instruments.clone());
    let names = GoNamesService::new(
        instruments.clone(),
        scopes.clone(),
        literals.clone(),
        ryo_language::TermsService,
    );
    let assignments = AssignmentsService::new(instruments.clone(), names.clone(), scopes.clone());
    let signatures = SignaturesService::new(
        ryo_language::CellsService,
        instruments.clone(),
        names.clone(),
    );
    let specs = SpecsService::new(
        ryo_language::CellsService,
        instruments.clone(),
        names.clone(),
    );
    let roles = RolesService;
    let definitions = DefinitionsService::new(
        instruments.clone(),
        assignments,
        names.clone(),
        roles,
        scopes.clone(),
        signatures.clone(),
        specs.clone(),
    );
    FileReaders {
        views,
        slots: SlotsService::new(
            instruments.clone(),
            definitions.clone(),
            names.clone(),
            scopes.clone(),
        ),
        definitions,
        names,
        scopes,
        signatures,
        specs,
        roles,
        constraints: ConstraintsService::new(instruments.clone()),
        modules: ModulesService::new(instruments.clone(), literals),
        diagnostics: ryo_language::DiagnosticRowsService::new(
            ryo_language::CellsService,
            instruments,
        ),
    }
}

/// The Go project implementation selected by this composition root.
type GoProject<P, I> = ProjectContract<
    P,
    I,
    domain::manifests::service::ManifestsService<I>,
    LinksService<I, ModulesService<I, LiteralsService<I>>>,
    ModulesService<I, LiteralsService<I>>,
    ryo_language::ProjectContextService,
>;

/// Compose the domain readers over the requested outbound ports.
fn project_over<I, P>(instruments: I, ports: P) -> GoProject<P, I>
where
    I: Instruments,
    P: ProjectPorts,
{
    let modules = ModulesService::new(
        instruments.clone(),
        LiteralsService::new(instruments.clone()),
    );
    let links = LinksService::new(instruments.clone(), modules.clone());
    ProjectContract::new(
        instruments.clone(),
        domain::manifests::service::ManifestsService::new(instruments),
        links,
        modules,
        |symbols, text| {
            ryo_language::SymbolTableService.intern_derived(
                symbols,
                ryo_language::ByteSlice::from(&[][..]),
                text,
            )
        },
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
                LiteralsService::new(instruments.clone()),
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
