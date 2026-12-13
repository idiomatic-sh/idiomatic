#![cfg_attr(doc, doc = include_str!("../README.md"))]
#![cfg_attr(not(doc), doc = env!("CARGO_PKG_DESCRIPTION"))]

pub(crate) mod inbound;
pub(crate) mod outbound;

mod composition;
mod domain;
use crate::composition::{HydrationWorker, ShapeWorker, shape_worker};
mod types;

pub use types::RustPoint;

use crate::domain::conditions::service::ConditionsService;
use crate::domain::dependencies::interface::ReadDeclarations as _;
use crate::domain::fields::service::FieldsService;
use crate::domain::file_view::types::RustWalk;
use crate::domain::labels::service::LabelsService;
use crate::domain::links::interface::MergeLinks as _;
use crate::domain::links::{service::LinksService, types::LinkMerger};
use crate::domain::numeric_literals::{
    interface::NumericLiterals, service::NumericLiteralsService,
};
use crate::domain::package_index::service::PackageIndexService;
use crate::domain::packages::interface::ReadPackages as _;
use crate::domain::packages::service::PackagesService;
use crate::domain::packages::types::PackageReader;
use crate::domain::paths::{interface::SelectProject as _, service::PathsService};
use crate::domain::rust_targets::interface::DiscoverTargets as _;
use crate::domain::syntax::constants::OPAQUE_MACROS;
use crate::inbound::use_cases::project::use_case::{ProjectContract, ProjectPorts};
use crate::inbound::use_cases::walk::use_case::WalkNotes;
use crate::inbound::use_cases::walk::use_case::WalkPorts;
use crate::outbound::conditions::factory::cargo_platform;
use crate::outbound::conditions::interface::ConditionsOutboundPort;
use crate::outbound::job_scheduling::factory::rayon as job_scheduler;
use crate::outbound::job_scheduling::interface::JobSchedulingOutboundPort;
use crate::outbound::manifest::factory::toml;
use crate::outbound::manifest::interface::ManifestOutboundPort;
use crate::outbound::notes::factory::postcard;
use crate::outbound::notes::interface::NotesOutboundPort;
use crate::outbound::pattern_matching::factory::globset;
use crate::outbound::pattern_matching::interface::PatternMatchingOutboundPort;
use crate::outbound::repository::factory::native;
use crate::outbound::repository::interface::RepositoryOutboundPort;
use crate::outbound::syntax::factory::ra_ap_syntax;
use crate::outbound::syntax::interface::SyntaxOutboundPort;
use crate::outbound::syntax::types::OpaqueMacros;
use ryo_language::ProjectContextService;
use ryo_language::author::concepts::element_reads::service::FirstTokenService;
use ryo_language::author::concepts::names::service::NameCompletionService;
use ryo_language::author::concepts::notes::service::NoteAssignmentService;
use ryo_language::{
    FixedNamesError, Instruments, LanguageConnection, LanguageRegistration, RootPath,
};

/// One traversal supplies file iteration, syntax queries and measured token lookups.
type RustReader<I, E, G = domain::syntax::service::SyntaxService<I>> =
    domain::rust_syntax::service::RustSyntaxService<
        E,
        ryo_language::NamesService,
        ryo_language::SymbolTableService,
        ryo_language::CellsService,
        I,
        FirstTokenService<E, I>,
        G,
        domain::model::service::ModelService<I, ShapeWorker<I>>,
    >;
/// Bind every operation on the syntax tree to the same selected traversal.
fn rust_reader<I, E>(elements: E, kit: I) -> RustReader<I, E>
where
    I: Instruments,
    E: ryo_language::ElementReads + Clone,
{
    reader_with_grammar(
        elements,
        domain::syntax::service::SyntaxService::new(kit.clone()),
        kit,
    )
}

/// Use the same grammar for element codes, interpretations and vocabulary.
fn reader_with_grammar<I, E, G>(elements: E, grammar: G, kit: I) -> RustReader<I, E, G>
where
    I: Instruments,
    E: ryo_language::ElementReads + Clone,
    G: domain::syntax::interface::Syntax,
{
    let tokens = FirstTokenService::new(elements.clone(), kit.clone());
    RustReader::new(
        elements,
        ryo_language::NamesService,
        ryo_language::SymbolTableService,
        ryo_language::CellsService,
        kit.clone(),
        domain::rust_syntax::types::SyntaxReaders {
            tokens,
            grammar,
            model: domain::model::service::ModelService::new(kit.clone(), shape_worker(kit)),
        },
    )
}

/// Selected Rust scopes reader.
type RustScopes<I, V> = domain::scopes::service::ScopesService<V, I>;
/// Selected Rust bindings reader.
type RustBindings<I, V> = domain::bindings::service::BindingsService<V, I, RustScopes<I, V>>;
/// Selected Rust references reader.
type RustReferences<I, V> = domain::references::service::ReferencesService<
    V,
    I,
    ryo_language::NamesService,
    ryo_language::SymbolTableService,
    RustScopes<I, V>,
>;
/// Selected Rust declarations reader.
type RustDeclarations<I, V, F> = domain::declarations::service::DeclarationsService<
    V,
    I,
    ryo_language::SymbolTableService,
    RustBindings<I, V>,
    RustReferences<I, V>,
    RustImplementations<I, V>,
    RustScopes<I, V>,
    F,
>;
/// Selected Rust implementations reader.
type RustImplementations<I, V> = domain::implementations::service::ImplementationsService<
    V,
    ryo_language::NamesService,
    NoteAssignmentService<ryo_language::NotesService, I>,
    I,
>;

/// Bind the owning walk's kit to token access and scope emission.
fn rust_scopes<V, I>(reader: V, instruments: I) -> RustScopes<I, V>
where
    V: domain::file_view::interface::ReadFile,
    I: Instruments,
{
    domain::scopes::service::ScopesService::new(reader, instruments)
}
/// Share the worker between the implementation index and its note assignments.
fn rust_implementations<I, V>(reader: V, instruments: I) -> RustImplementations<I, V>
where
    V: domain::file_view::interface::ReadFile,
    I: Instruments,
{
    domain::implementations::service::ImplementationsService::new(
        reader,
        ryo_language::NamesService,
        NoteAssignmentService::new(ryo_language::NotesService, instruments.clone()),
        instruments,
    )
}
/// Stored number reader for the parser's literal encoding.
type RustNumbers<I, V> = <NumericLiteralsService<I> as NumericLiterals>::Writer<
    V,
    I,
    ryo_language::DecodedService,
    ryo_language::SymbolTableService,
>;
/// Concrete writers selected for each Rust worker.
type RustWriters<I, V, F> = domain::file_view::types::RelationWriters<
    domain::attribute_paths::service::AttributePathsService<V, I, ryo_language::NamesService>,
    domain::imports::service::ImportsService<
        V,
        I,
        RustReferences<I, V>,
        ryo_language::NamesService,
        ryo_language::SymbolTableService,
        RustScopes<I, V>,
    >,
    domain::resolutions::service::ResolutionsService<
        V,
        I,
        RustReferences<I, V>,
        RustDeclarations<I, V, F>,
    >,
    domain::string_literals::service::StringLiteralsService<
        V,
        I,
        ryo_language::DecodedService,
        RustScopes<I, V>,
        ryo_language::SymbolTableService,
    >,
    domain::visibilities::service::VisibilitiesService<
        V,
        I,
        RustDeclarations<I, V, F>,
        NameCompletionService<ryo_language::NamesService, I>,
    >,
    RustBindings<I, V>,
    RustReferences<I, V>,
    RustScopes<I, V>,
    RustDeclarations<I, V, F>,
    RustNumbers<I, V>,
>;
/// Rust worker with the same file access policy for every relation.
type RustFiles<I, V, F> = domain::file_view::service::FileViewService<I, V, RustWriters<I, V, F>>;

/// Select the file reader and every specialized writer together.
fn build_files<I, V, F>(reader: V, instruments: I, refinements: F) -> RustFiles<I, V, F>
where
    I: Instruments,
    V: domain::file_view::interface::ReadFile + Clone,
    F: domain::refinements::interface::Refinements + Clone,
{
    let scopes = rust_scopes(reader.clone(), instruments.clone());
    let bindings = domain::bindings::service::BindingsService::new(
        reader.clone(),
        instruments.clone(),
        scopes.clone(),
    );
    let references = domain::references::service::ReferencesService::new(
        reader.clone(),
        instruments.clone(),
        ryo_language::NamesService,
        ryo_language::SymbolTableService,
        scopes.clone(),
    );
    let declarations = domain::declarations::service::DeclarationsService::new(
        reader.clone(),
        instruments.clone(),
        domain::declarations::types::DeclarationParts {
            symbols: ryo_language::SymbolTableService,
            bindings: bindings.clone(),
            references: references.clone(),
            implementations: rust_implementations(reader.clone(), instruments.clone()),
            scopes: scopes.clone(),
            refinements,
        },
    );
    let writers = domain::file_view::types::RelationWriters {
        attribute_paths: domain::attribute_paths::service::AttributePathsService::new(
            reader.clone(),
            instruments.clone(),
            ryo_language::NamesService,
        ),
        imports: domain::imports::service::ImportsService::new(
            reader.clone(),
            instruments.clone(),
            references.clone(),
            ryo_language::NamesService,
            ryo_language::SymbolTableService,
            scopes.clone(),
        ),
        resolutions: domain::resolutions::service::ResolutionsService::new(
            reader.clone(),
            instruments.clone(),
            references.clone(),
            declarations.clone(),
        ),
        string_literals: domain::string_literals::service::StringLiteralsService::new(
            reader.clone(),
            instruments.clone(),
            ryo_language::DecodedService,
            scopes.clone(),
            ryo_language::SymbolTableService,
        ),
        visibilities: domain::visibilities::service::VisibilitiesService::new(
            reader.clone(),
            instruments.clone(),
            declarations.clone(),
            NameCompletionService::new(ryo_language::NamesService, instruments.clone()),
        ),
        bindings,
        references,
        scopes,
        declarations,
        numeric_literals: domain::numeric_literals::types::NumberWriter {
            reader: reader.clone(),
            instruments: instruments.clone(),
            decoded: ryo_language::DecodedService,
            symbols: ryo_language::SymbolTableService,
        },
    };
    domain::file_view::service::FileViewService::new(reader, instruments, writers)
}

/// Walk collaborators selected by the Rust provider.
type RustWalkPorts<S, N, I> = WalkAssembly<S, N, I, ryo_language::ElementReadsService>;
/// Use one selected preorder traversal for every consumer of the walked file.
type WalkAssembly<S, N, I, E> = WalkPorts<
    S,
    N,
    I,
    RustExtractor<I, E>,
    RustShapeReader<I, E>,
    RustMentions<I, RustReader<I, E>>,
    ryo_language::BuildersService,
    HydrationWorker<I, ryo_language::ExpansionMarksService>,
    inbound::use_cases::walk::service::RustVocabularyService<RustReader<I, E>, LabelsService<I>, I>,
    RustFiles<I, RustReader<I, E>, domain::refinements::service::RefinementsService<I>>,
    domain::language::service::LanguageService<I>,
    FieldsService<I, LabelsService<I>, domain::syntax::service::SyntaxService<I>>,
>;
/// Macro mention readers for one worker.
type RustMentions<I, V> = domain::mention::service::MentionService<I, V, RustScopes<I, V>>;
/// Structural shape readers for one worker.
type RustShapeReader<I, E> = domain::rust_shapes::service::RustShapesService<
    I,
    E,
    ryo_language::DecodedService,
    ryo_language::SymbolTableService,
    ShapeWorker<I>,
    domain::syntax::service::SyntaxService<I>,
>;
/// Note readers for one worker.
type RustExtractor<I, E> = domain::fact_extraction::service::FactExtractionService<
    I,
    E,
    ryo_language::DecodedService,
    domain::syntax::service::SyntaxService<I>,
>;

/// Bind mention extraction and its enclosing scope lookup to one selected reader.
fn mentions<I, V>(reader: V, kit: I) -> RustMentions<I, V>
where
    I: Instruments,
    V: domain::file_view::interface::ReadFile + Clone,
{
    RustMentions::new(reader.clone(), rust_scopes(reader, kit.clone()), kit)
}
/// Bind shape preparation and symbol decoding for this worker.
fn rust_shapes<I, E>(elements: E, kit: I) -> RustShapeReader<I, E>
where
    I: Instruments,
    E: ryo_language::ElementReads,
{
    RustShapeReader::new(
        elements,
        ryo_language::DecodedService,
        ryo_language::SymbolTableService,
        shape_worker(kit.clone()),
        domain::syntax::service::SyntaxService::new(kit.clone()),
        kit,
    )
}
/// Read module notes with the selected syntax and text readers.
fn note_extractor<I, E>(elements: E, kit: I) -> RustExtractor<I, E>
where
    I: Instruments,
    E: ryo_language::ElementReads,
{
    RustExtractor::new(
        elements,
        ryo_language::DecodedService,
        domain::syntax::service::SyntaxService::new(kit.clone()),
        kit,
    )
}

/// The Rust manifest projections combine link, package and dependency operations.
type CargoRows<I> = domain::links::types::RowParts<
    LinksService<I>,
    PackagesService<I, ryo_language::SymbolTableService>,
    domain::dependencies::service::DependenciesService<I>,
>;

/// Supply source-independent symbol interning for generated Cargo rows.
fn cargo_rows<I>(kit: I) -> CargoRows<I>
where
    I: Instruments,
{
    composition::cargo_rows(kit, ryo_language::SymbolTableService)
}

/// Manifest dependency resolution selected by the Rust provider.
type CargoDeclarations<I> =
    <domain::dependencies::service::DependenciesService<I> as domain::dependencies::interface::Dependencies>::Reader<PathsService<I>, CargoPlatforms<I>>;
/// Workspace resolver bound to the project worker.
type CargoWorkspaces<I> =
    domain::workspaces::service::WorkspacesService<PathsService<I>, CargoDeclarations<I>, I>;
/// A complete Cargo package reader selected at the provider root.
type CargoReader<I> = <PackagesService<I, ryo_language::SymbolTableService> as domain::packages::interface::Packages>::Reader<
    I,
    PathsService<I>,
    CargoWorkspaces<I>,
    <domain::rust_targets::service::RustTargetsService<I> as domain::rust_targets::interface::RustTargets>::Discovery<PathsService<I>>,
    CargoDeclarations<I>,
>;

/// Bind manifest dependency discovery.
fn declarations<I>(kit: I) -> CargoDeclarations<I>
where
    I: Instruments,
{
    domain::dependencies::types::DeclarationReader::new(
        PathsService::new(kit.clone()),
        platform_batch(kit),
    )
}

/// Bind Cargo workspace membership and input selection.
fn workspaces<I>(kit: I) -> CargoWorkspaces<I>
where
    I: Instruments,
{
    domain::workspaces::service::WorkspacesService::new(
        PathsService::new(kit.clone()),
        declarations(kit.clone()),
        kit,
    )
}

/// Bind the worker and its package discovery collaborators.
fn package_reader<I>(kit: I) -> CargoReader<I>
where
    I: Instruments,
{
    PackageReader::new(
        kit.clone(),
        PathsService::new(kit.clone()),
        workspaces(kit.clone()),
        domain::rust_targets::types::TargetDiscovery::new(PathsService::new(kit.clone())),
        declarations(kit),
    )
}

/// Platform requests fulfilled on the project worker.
type CargoPlatforms<I> = ConditionsService<I, PathsService<I>>;
/// Bind Cargo platform lookup to the project's path and measurement services.
fn platform_batch<I>(kit: I) -> CargoPlatforms<I>
where
    I: Instruments,
{
    CargoPlatforms::new(PathsService::new(kit.clone()), kit)
}

/// External dependency bindings for the project worker.
type CargoBatch<I> = <domain::dependencies::service::DependenciesService<I> as domain::dependencies::interface::Dependencies>::Batch<I, domain::rust_targets::service::RustTargetsService<I>>;

/// Resolve Cargo renames with the same crate naming rules as target discovery.
fn dependency_batch<I>(kit: I) -> CargoBatch<I>
where
    I: Instruments,
{
    use domain::dependencies::interface::Batch as _;
    CargoBatch::new(
        domain::rust_targets::service::RustTargetsService::new(kit.clone()),
        kit,
    )
}

/// Project request selector for the provider's repository path conventions.
type CargoSelection<I> = <PathsService<I> as domain::paths::interface::Paths>::Selector<I>;

/// Provider-owned enumeration of retained Cargo targets.
type CargoTargets<I> = <domain::rust_targets::service::RustTargetsService<I> as domain::rust_targets::interface::RustTargets>::Batch<I, PathsService<I>>;
/// Bind Cargo target enumeration to the repository path conventions.
fn target_batch<I>(kit: I) -> CargoTargets<I>
where
    I: Instruments,
{
    use domain::rust_targets::interface::Batch as _;
    CargoTargets::new(PathsService::new(kit.clone()), kit)
}
/// Package ownership for a resolved project.
type CargoIndex<I> = PackageIndexService<I, PathsService<I>, CargoTargets<I>>;
/// Choose repository paths and target enumeration once per indexer.
fn package_index<I>(kit: I) -> CargoIndex<I>
where
    I: Instruments,
{
    PackageIndexService::new(
        PathsService::new(kit.clone()),
        target_batch(kit.clone()),
        kit,
    )
}

/// Per-project module traversal and link resolution selected for Rust.
type CargoLinker<I> = <LinksService<I> as domain::links::interface::Links>::Merger<
    I,
    domain::fact_notes::service::FactNotesService<I>,
    PathsService<I>,
    CargoBatch<I>,
    CargoIndex<I>,
    domain::module_tree::service::ModuleTreeService<I, PathsService<I>>,
>;

/// Share the project worker's measuring kit across module traversal and link resolution.
fn link_merger<I>(kit: I) -> CargoLinker<I>
where
    I: Instruments,
{
    LinkMerger::new(
        PathsService::new(kit.clone()),
        dependency_batch(kit.clone()),
        package_index(kit.clone()),
        domain::module_tree::service::ModuleTreeService::new(
            PathsService::new(kit.clone()),
            kit.clone(),
        ),
        domain::fact_notes::service::FactNotesService::new(kit.clone()),
        kit,
    )
}

/// Manifest roles selected for the Cargo worker.
type CargoManifests<I> =
    domain::manifests::service::ManifestsService<I, ryo_language::FilesService<I>>;

/// Keep file classification and manifest inspection on the project worker.
fn cargo_manifests<I>(instruments: I) -> CargoManifests<I>
where
    I: Instruments,
{
    domain::manifests::service::ManifestsService::new(
        instruments.clone(),
        ryo_language::FilesService::new(instruments),
    )
}

/// Production project environment wiring all Rust outbound adapters and the injected kit.
#[derive(Debug)]
struct RustProjectPorts<M, P, S, C, N, I>
where
    I: Instruments,
{
    /// Cargo manifest classification.
    manifest_roles: CargoManifests<I>,
    /// Readers shared by resolution and manifest dispatch.
    readers: CargoRows<I>,
    /// Indexes retained repository files before linking.
    indexer: CargoIndex<I>,
    /// Decides which project phases the request requires.
    selector: CargoSelection<I>,
    /// Reads packages once per workspace discovery round.
    package_reader: CargoReader<I>,
    /// Repository path semantics.
    paths: PathsService<I>,
    /// Cargo platform batches.
    platforms: CargoPlatforms<I>,
    /// Project receipt construction.
    context: ProjectContextService,
    /// Serial project link merger.
    merger: CargoLinker<I>,
    /// Cargo manifest parser.
    manifest: M,
    /// Workspace glob matcher.
    matching: P,
    /// Parallel job scheduler running on the caller's worker pool.
    scheduler: S,
    /// Cargo platform `cfg(...)` evaluator.
    conditions: C,
    /// Per-file note codec.
    notes: N,
    /// Measuring kit handed in at link time.
    instruments: I,
}

impl<M, P, S, C, N, I> ProjectPorts for RustProjectPorts<M, P, S, C, N, I>
where
    M: ManifestOutboundPort,
    P: PatternMatchingOutboundPort,
    S: JobSchedulingOutboundPort,
    C: ConditionsOutboundPort,
    N: NotesOutboundPort,
    I: Instruments,
{
    type Manifest = M;
    type Matching = P;
    type Scheduler = S;
    type Conditions = C;
    type Notes = N;
    type Indexer = CargoIndex<I>;
    type Selector = CargoSelection<I>;
    type PackageReader = CargoReader<I>;
    type Merger = CargoLinker<I>;
    type Kit = I;

    fn manifest(&self) -> &Self::Manifest {
        &self.manifest
    }

    fn open_repository(&self, root: &RootPath) -> impl RepositoryOutboundPort {
        native(self.instruments.clone(), root.clone())
    }

    fn matching(&self) -> &Self::Matching {
        &self.matching
    }

    fn scheduler(&self) -> &Self::Scheduler {
        &self.scheduler
    }

    fn conditions(&self) -> &Self::Conditions {
        &self.conditions
    }

    fn notes(&self) -> &Self::Notes {
        &self.notes
    }

    fn selector(&self) -> &Self::Selector {
        &self.selector
    }

    type ManifestRoles = CargoManifests<I>;
    fn manifest_roles(&self) -> &Self::ManifestRoles {
        &self.manifest_roles
    }
    type Paths = PathsService<I>;
    fn paths(&self) -> &Self::Paths {
        &self.paths
    }
    type Rows = CargoRows<I>;
    fn readers(&self) -> &Self::Rows {
        &self.readers
    }

    type Platforms = CargoPlatforms<I>;
    fn platforms(&self) -> &Self::Platforms {
        &self.platforms
    }
    type ProjectContext = ProjectContextService;
    fn context(&self) -> &Self::ProjectContext {
        &self.context
    }
    fn package_reader(&self) -> &Self::PackageReader {
        &self.package_reader
    }

    fn indexer(&self) -> &Self::Indexer {
        &self.indexer
    }

    fn merger(&self) -> &Self::Merger {
        &self.merger
    }

    fn instruments(&self) -> &Self::Kit {
        &self.instruments
    }
}

/// Bind both parser passes to the grammar, literal policy and recorder.
fn parser<I>(opaque: OpaqueMacros<'static>, kit: I) -> impl SyntaxOutboundPort
where
    I: Instruments,
{
    ra_ap_syntax(
        opaque,
        kit.clone(),
        NumericLiteralsService::new(kit.clone()),
        ryo_language::DecodedService,
        domain::syntax::service::SyntaxService::new(kit),
    )
}

/// Builds the concrete Rust walk wired with its parser, notes codec, and measuring kit.
fn build_walk<I>(
    instruments: I,
) -> RustWalk<RustWalkPorts<impl SyntaxOutboundPort, impl NotesOutboundPort, I>>
where
    I: Instruments,
{
    walk_with_elements(ryo_language::ElementReadsService, instruments)
}
/// Apply the provider's element reader consistently to relations, mentions, shapes and notes.
fn walk_with_elements<E, I>(
    elements: E,
    instruments: I,
) -> RustWalk<WalkAssembly<impl SyntaxOutboundPort, impl NotesOutboundPort, I, E>>
where
    I: Instruments,
    E: ryo_language::ElementReads + Clone,
{
    let reader = rust_reader(elements.clone(), instruments.clone());
    let labels = LabelsService::new(instruments.clone());
    RustWalk {
        ports: WalkPorts {
            builders: ryo_language::BuildersService,
            hydration: composition::hydration(
                instruments.clone(),
                ryo_language::ExpansionMarksService,
            ),
            vocabulary: inbound::use_cases::walk::service::RustVocabularyService::new(
                instruments.clone(),
                reader.clone(),
                labels.clone(),
            ),
            files: build_files(
                reader.clone(),
                instruments.clone(),
                domain::refinements::service::RefinementsService::new(instruments.clone()),
            ),
            fields: FieldsService::new(
                labels,
                domain::syntax::service::SyntaxService::new(instruments.clone()),
                instruments.clone(),
            ),
            mentions: mentions(reader, instruments.clone()),
            shapes: rust_shapes(elements.clone(), instruments.clone()),
            language: domain::language::service::LanguageService::new(instruments.clone()),
            syntax: parser(OpaqueMacros(&OPAQUE_MACROS), instruments.clone()),
            notes: WalkNotes {
                facts: note_extractor(elements, instruments.clone()),
                codec: postcard(instruments.clone()),
            },
            instruments,
        },
    }
}

/// Builds the concrete Rust project reader wired with its outbound adapters and measuring kit.
fn build_project<I>(
    instruments: I,
) -> ProjectContract<
    impl ProjectPorts<Rows = CargoRows<I>>,
    impl domain::link_state::interface::LinkState,
>
where
    I: Instruments,
{
    let listing = domain::link_state::service::LinkStateService::new(instruments.clone());
    ProjectContract::new(
        RustProjectPorts {
            manifest_roles: cargo_manifests(instruments.clone()),
            readers: cargo_rows(instruments.clone()),
            indexer: package_index(instruments.clone()),
            selector: CargoSelection::new(instruments.clone()),
            paths: PathsService::new(instruments.clone()),
            platforms: platform_batch(instruments.clone()),
            context: ProjectContextService,
            package_reader: package_reader(instruments.clone()),
            merger: link_merger(instruments.clone()),
            manifest: toml(instruments.clone()),
            matching: globset(instruments.clone()),
            scheduler: job_scheduler(instruments.clone()),
            conditions: cargo_platform(instruments.clone()),
            notes: postcard(instruments.clone()),
            instruments,
        },
        listing,
    )
}

/// The Rust language, composed over its ports: what an edge links to read Rust.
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
    let readers = project.env.readers().clone();
    ryo_language::link!(
        domain::language::constants::NAME,
        walk: walk,
        project: project,
        manifests: inbound::use_cases::project::use_case::RustManifests,
        readers: readers,
        dictionaries: ryo_language::DictionaryFactory::new(instruments.clone()),
        instruments: instruments,
    )
}

/// Registers the Rust language's concrete walk and project reader with `registrar`.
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
    let readers = project.env.readers().clone();
    ryo_language::link!(
        domain::language::constants::NAME,
        walk: walk,
        project: project,
        manifests: inbound::use_cases::project::use_case::RustManifests,
        readers: readers,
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
