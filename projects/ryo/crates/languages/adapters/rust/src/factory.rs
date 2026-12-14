//! Link or register this provider with caller-supplied dependencies.

use crate::domain::bindings::service::BindingsService;
use crate::domain::conditions::service::ConditionsService;
use crate::domain::declarations::service::DeclarationsService;
use crate::domain::dependencies::interface::ReadDeclarations as _;
use crate::domain::fields::{interface::Fields as _, service::FieldsService};
use crate::domain::file_view::types::{FileParts, RustWalk};
use crate::domain::links::interface::MergeLinks as _;
use crate::domain::links::{service::LinksService, types::LinkMerger};
use crate::domain::numeric_literals::service::NumericLiteralsService;
use crate::domain::package_index::service::PackageIndexService;
use crate::domain::packages::interface::ReadPackages as _;
use crate::domain::packages::service::PackagesService;
use crate::domain::packages::types::PackageReader;
use crate::domain::paths::{interface::SelectProject as _, service::PathsService};
use crate::domain::references::service::ReferencesService;
use crate::domain::relations::collections::relations::{
    annotates::item::AnnotatesItem, assigns::item::AssignsItem,
    attribute_path::item::AttributePathItem, call_argument::item::CallArgumentItem,
    comment::item::CommentItem, decorates::item::DecoratesItem, defines::item::DefinesItem,
    expression_shape::item::ExpressionShapeItem, function::item::FunctionItem,
    inherits::item::InheritsItem, numeric_literal::item::NumericLiteralItem,
    parameter::item::ParameterItem, reference::item::ReferenceItem, resolves::item::ResolvesItem,
    scope::item::ScopeItem, static_call::item::StaticCallItem,
    static_import::item::StaticImportItem, string_literal::item::StringLiteralItem,
    syntax_error::item::SyntaxErrorItem, visibility::item::VisibilityItem,
};
use crate::domain::rust_targets::interface::DiscoverTargets as _;
use crate::domain::syntax::constants::OPAQUE_MACROS;
use crate::domain::{attribute_paths, imports, resolutions, string_literals, visibilities};
use crate::domain::{
    bindings::service::BindingWriter, declarations::service::DeclarationWriter,
    numeric_literals::service::NumberWriter, references::service::ReferenceWriter,
    scopes::service::ScopeWriter,
};
use crate::inbound::use_cases::project::use_case::{ProjectContract, ProjectPorts};
use crate::inbound::use_cases::walk::readers::source_location::composition::SourceLocationItem;
use crate::inbound::use_cases::walk::use_case::WalkNotes;
use crate::inbound::use_cases::walk::use_case::WalkPorts;
use crate::outbound::conditions::factory::cargo_platform;
use crate::outbound::conditions::interface::ConditionsPort;
use crate::outbound::job_scheduling::factory::rayon as job_scheduler;
use crate::outbound::job_scheduling::interface::JobSchedulingPort;
use crate::outbound::manifest::factory::toml;
use crate::outbound::manifest::interface::ManifestPort;
use crate::outbound::notes::factory::postcard;
use crate::outbound::notes::interface::NotesPort;
use crate::outbound::pattern_matching::factory::globset;
use crate::outbound::pattern_matching::interface::PatternMatchingPort;
use crate::outbound::repository::factory::native;
use crate::outbound::repository::interface::RepositoryPort;
use crate::outbound::syntax::interface::SyntaxOutboundPort;
use crate::outbound::syntax::types::OpaqueMacros;
use ryo_language::ProjectContextService;
use ryo_language::{FillItem, Instruments, RootPath};

/// Walk collaborators selected by the Rust provider.
pub(crate) type RustWalkPorts<S, N, I, L, V, M, H> = WalkPorts<
    S,
    N,
    I,
    RustExtractor<I>,
    H,
    M,
    ryo_language::BuildersService,
    ryo_language::ExpansionMarksService,
    FieldsService,
    V,
    crate::domain::model::service::ModelService,
    L,
    crate::domain::fields::types::FieldClassifier<I>,
>;
/// Structural shape readers for one worker.
type RustShapeReader<I> = crate::domain::rust_shapes::service::RustShapesService<
    I,
    ryo_language::ElementReadsService,
    ryo_language::DecodedService,
    ryo_language::SymbolTableService,
    ryo_language::ShapesService,
>;
/// Note readers for one worker.
type RustExtractor<I> = crate::domain::fact_extraction::service::FactExtractionService<
    I,
    ryo_language::ElementReadsService,
    ryo_language::DecodedService,
>;

/// Select preorder traversal for a Rust worker.
pub(crate) fn file_view(
    instruments: impl Instruments,
    elements: impl ryo_language::ElementReads + Clone + Send + Sync,
) -> impl crate::domain::file_view::interface::FileViewServicePort + Clone + Send + Sync {
    crate::domain::file_view::factory::new(instruments, elements, ryo_language::SymbolTableService)
}

/// Keep each typed reader on the worker. Each getter borrows its selected implementation.
macro_rules! relation_readers {
    ($($name:ident: $relation:ident;)+) => {
        /// Typed readers owned by a Rust worker.
        struct RustReaders<$($relation),+> {
            $(
                #[doc = stringify!($relation)]
                $name: $relation,
            )+
        }

        impl<I: Instruments, $($relation),+> crate::domain::file_view::interface::RelationReadersServicePort<I> for RustReaders<$($relation),+>
        where
            $($relation: for<'a> FillItem<
                    Instruments = I,
                    Relation = ryo_language::$relation,
                    File<'a> = FileParts<'a>,
                >),+
        {
            $(
                fn $name(&self) -> &impl for<'a> FillItem<
                    Instruments = I,
                    Relation = ryo_language::$relation,
                    File<'a> = FileParts<'a>,
                > {
                    &self.$name
                }
            )+
        }
    };
}

relation_readers! {
    annotates: Annotates;
    assigns: Assigns;
    attribute_path: AttributePath;
    call_argument: CallArgument;
    comment: Comment;
    decorates: Decorates;
    defines: Defines;
    expression_shape: ExpressionShape;
    function: Function;
    inherits: Inherits;
    numeric_literal: NumericLiteral;
    parameter: Parameter;
    reference: Reference;
    resolves: Resolves;
    scope: Scope;
    source_location: SourceLocation;
    static_call: StaticCall;
    static_import: StaticImport;
    string_literal: StringLiteral;
    syntax_error: SyntaxError;
    visibility: Visibility;
}

/// Build all readers once, before a worker visits any files.
fn relation_readers<I>(
    instruments: I,
    view: impl crate::domain::file_view::interface::FileViewServicePort + Clone + Send + Sync,
    elements: impl ryo_language::ElementReads + Copy + Send + Sync + 'static,
    cells: impl ryo_language::Cells + Copy + Send + Sync + 'static,
    scopes: impl crate::domain::scopes::interface::Scopes + Copy + Send + Sync + 'static,
) -> impl crate::domain::file_view::interface::RelationReadersServicePort<I> + Send + Sync
where
    I: Instruments,
{
    let bindings = BindingWriter::new(
        instruments.clone(),
        view.clone(),
        elements,
        cells,
        BindingsService,
        scopes,
    );
    let declarations = DeclarationWriter::new(
        instruments.clone(),
        view.clone(),
        elements,
        cells,
        DeclarationsService,
        scopes,
    );
    let scope_rows = ScopeWriter::new(instruments.clone(), view.clone(), elements, cells, scopes);
    let references = ReferenceWriter::new(
        instruments.clone(),
        view.clone(),
        elements,
        cells,
        ReferencesService,
        scopes,
    );
    let numbers = NumberWriter::new(
        instruments.clone(),
        view.clone(),
        elements,
        cells,
        NumericLiteralsService,
    );
    RustReaders {
        annotates: AnnotatesItem::new(instruments.clone(), bindings.clone()),
        assigns: AssignsItem::new(instruments.clone(), bindings.clone()),
        attribute_path: AttributePathItem::new(
            instruments.clone(),
            attribute_paths::factory::new(instruments.clone(), view.clone(), elements, cells),
        ),
        call_argument: CallArgumentItem::new(instruments.clone(), references.clone()),
        comment: CommentItem::new(instruments.clone(), view.clone(), elements, cells),
        decorates: DecoratesItem::new(instruments.clone(), references.clone()),
        defines: DefinesItem::new(instruments.clone(), declarations.clone()),
        expression_shape: ExpressionShapeItem::new(
            instruments.clone(),
            view.clone(),
            rust_shapes(instruments.clone()),
            elements,
            cells,
            ryo_language::ShapesService,
        ),
        function: FunctionItem::new(instruments.clone(), scope_rows.clone()),
        inherits: InheritsItem::new(instruments.clone(), declarations),
        numeric_literal: NumericLiteralItem::new(instruments.clone(), numbers),
        parameter: ParameterItem::new(instruments.clone(), bindings),
        reference: ReferenceItem::new(instruments.clone(), references.clone()),
        resolves: ResolvesItem::new(
            instruments.clone(),
            resolutions::factory::new(instruments.clone(), view.clone(), elements, cells),
        ),
        scope: ScopeItem::new(instruments.clone(), scope_rows),
        source_location: SourceLocationItem::new(
            instruments.clone(),
            view.clone(),
            crate::domain::model::service::RustLineIndex::new(instruments.clone()),
            elements,
            cells,
        ),
        static_call: StaticCallItem::new(instruments.clone(), references),
        static_import: StaticImportItem::new(
            instruments.clone(),
            imports::factory::new(instruments.clone(), view.clone(), elements, cells, scopes),
        ),
        string_literal: StringLiteralItem::new(
            instruments.clone(),
            string_literals::factory::new(
                instruments.clone(),
                view.clone(),
                elements,
                cells,
                scopes,
            ),
        ),
        syntax_error: SyntaxErrorItem::new(instruments.clone(), view.clone(), elements),
        visibility: VisibilityItem::new(
            instruments.clone(),
            visibilities::factory::new(instruments, view, elements, cells),
        ),
    }
}

/// Bind shape preparation and symbol decoding for this worker.
pub(crate) fn rust_shapes<I>(kit: I) -> RustShapeReader<I>
where
    I: Instruments,
{
    RustShapeReader::new(
        ryo_language::ElementReadsService,
        ryo_language::DecodedService,
        ryo_language::SymbolTableService,
        ryo_language::ShapesService,
        kit,
    )
}
/// Read module notes with the selected syntax and text readers.
pub(crate) fn note_extractor<I>(kit: I) -> RustExtractor<I>
where
    I: Instruments,
{
    RustExtractor::new(
        ryo_language::ElementReadsService,
        ryo_language::DecodedService,
        kit,
    )
}

/// Manifest dependency resolution selected by the Rust provider.
type CargoDeclarations =
    <crate::domain::dependencies::service::DependenciesService as crate::domain::dependencies::interface::Dependencies>::Reader<PathsService, ConditionsService>;
/// Workspace resolver bound to the project worker.
type CargoWorkspaces<I> =
    crate::domain::workspaces::service::WorkspacesService<PathsService, CargoDeclarations, I>;
/// A complete Cargo package reader selected at the provider root.
pub(crate) type CargoReader<I> = <PackagesService as crate::domain::packages::interface::Packages>::Reader<
    I,
    PathsService,
    CargoWorkspaces<I>,
    <crate::domain::rust_targets::service::RustTargetsService as crate::domain::rust_targets::interface::RustTargets>::Discovery<PathsService>,
    CargoDeclarations,
>;

/// Bind manifest dependency discovery.
pub(crate) fn declarations() -> CargoDeclarations {
    crate::domain::dependencies::types::DeclarationReader::new(PathsService, ConditionsService)
}

/// Bind Cargo workspace membership and input selection.
pub(crate) fn workspaces<I>(kit: I) -> CargoWorkspaces<I>
where
    I: Instruments,
{
    crate::domain::workspaces::service::WorkspacesService::new(PathsService, declarations(), kit)
}

/// Bind the worker and its package discovery collaborators.
pub(crate) fn package_reader<I>(kit: I) -> CargoReader<I>
where
    I: Instruments,
{
    PackageReader::new(
        kit.clone(),
        PathsService,
        workspaces(kit),
        crate::domain::rust_targets::types::TargetDiscovery::new(PathsService),
        declarations(),
    )
}

/// Platform requests fulfilled on the project worker.
pub(crate) type CargoPlatforms<I> =
    <ConditionsService as crate::domain::conditions::interface::Conditions>::Batch<I, PathsService>;
/// Bind Cargo platform lookup to the project's path and measurement services.
pub(crate) fn platform_batch<I>(kit: I) -> CargoPlatforms<I>
where
    I: Instruments,
{
    use crate::domain::conditions::interface::Batch as _;
    CargoPlatforms::new(PathsService, kit)
}

/// External dependency bindings for the project worker.
type CargoBatch<I> = <crate::domain::dependencies::service::DependenciesService as crate::domain::dependencies::interface::Dependencies>::Batch<I, crate::domain::rust_targets::service::RustTargetsService>;

/// Resolve Cargo renames with the same crate naming rules as target discovery.
pub(crate) fn dependency_batch<I>(kit: I) -> CargoBatch<I>
where
    I: Instruments,
{
    use crate::domain::dependencies::interface::Batch as _;
    CargoBatch::new(
        crate::domain::rust_targets::service::RustTargetsService,
        kit,
    )
}

/// Project request selector for the provider's repository path conventions.
pub(crate) type CargoSelection<I> =
    <PathsService as crate::domain::paths::interface::Paths>::Selector<I>;

/// Provider-owned enumeration of retained Cargo targets.
type CargoTargets<I> = <crate::domain::rust_targets::service::RustTargetsService as crate::domain::rust_targets::interface::RustTargets>::Batch<I, PathsService>;
/// Bind Cargo target enumeration to the repository path conventions.
pub(crate) fn target_batch<I>(kit: I) -> CargoTargets<I>
where
    I: Instruments,
{
    use crate::domain::rust_targets::interface::Batch as _;
    CargoTargets::new(PathsService, kit)
}
/// Package ownership for a resolved project.
pub(crate) type CargoIndex<I> = PackageIndexService<I, PathsService, CargoTargets<I>>;
/// Choose repository paths and target enumeration once per indexer.
pub(crate) fn package_index<I>(kit: I) -> CargoIndex<I>
where
    I: Instruments,
{
    PackageIndexService::new(PathsService, target_batch(kit.clone()), kit)
}

/// Per-project module traversal and link resolution selected for Rust.
pub(crate) type CargoLinker<I> = <LinksService as crate::domain::links::interface::Links>::Merger<
    I,
    crate::domain::fact_notes::service::FactNotesService<I>,
    PathsService,
    CargoBatch<I>,
    CargoIndex<I>,
    crate::domain::module_tree::service::ModuleTreeService<I, PathsService>,
>;

/// Share the project worker's measuring kit across module traversal and link resolution.
pub(crate) fn link_merger<I>(kit: I) -> CargoLinker<I>
where
    I: Instruments,
{
    LinkMerger::new(
        PathsService,
        dependency_batch(kit.clone()),
        package_index(kit.clone()),
        crate::domain::module_tree::service::ModuleTreeService::new(PathsService, kit.clone()),
        crate::domain::fact_notes::service::FactNotesService::new(kit.clone()),
        kit,
    )
}

/// Production project environment wiring all Rust outbound adapters and the injected kit.
#[derive(Debug)]
struct RustProjectPorts<M, P, S, C, N, I, R>
where
    I: Instruments,
{
    /// Indexes retained repository files before linking.
    indexer: CargoIndex<I>,
    /// Decides which project phases the request requires.
    selector: CargoSelection<I>,
    /// Reads packages once per workspace discovery round.
    package_reader: CargoReader<I>,
    /// Repository path semantics.
    paths: PathsService,
    /// Project link analysis.
    links: LinksService,
    /// Cargo platform batches.
    platforms: CargoPlatforms<I>,
    /// Project receipt construction.
    context: ProjectContextService,
    /// Serial project link merger.
    merger: CargoLinker<I>,
    /// Classifier for Cargo manifest paths.
    manifest_roles: R,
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

impl<M, P, S, C, N, I, R> ProjectPorts for RustProjectPorts<M, P, S, C, N, I, R>
where
    R: crate::domain::manifests::interface::ManifestsServicePort + Send + Sync,
    M: ManifestPort,
    P: PatternMatchingPort,
    S: JobSchedulingPort,
    C: ConditionsPort,
    N: NotesPort,
    I: Instruments,
{
    type ManifestRoles = R;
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

    fn open_repository(&self, root: &RootPath) -> impl RepositoryPort {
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

    fn manifest_roles(&self) -> &Self::ManifestRoles {
        &self.manifest_roles
    }

    type Paths = PathsService;
    fn paths(&self) -> &Self::Paths {
        &self.paths
    }
    type Links = LinksService;
    fn links(&self) -> &Self::Links {
        &self.links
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

/// Bind the selected inputs once and construct a walk for each reader.
fn build_walk<I, L>(
    instruments: I,
    language: impl Fn(I) -> L + Send + Sync + 'static,
) -> impl ryo_language::WalkFactoryServicePort<
    Worker: ryo_language::walk::interface::WalkProviderServicePort<Instruments = I>,
>
where
    I: Instruments,
    L: ryo_language::walk::interface::LanguageServicePort + Send + Sync + 'static,
{
    move || {
        let elements = ryo_language::ElementReadsService;
        build_worker(
            instruments.clone(),
            language(instruments.clone()),
            file_view(instruments.clone(), elements),
            elements,
            ryo_language::CellsService,
            crate::domain::scopes::service::ScopesService,
        )
    }
}

/// Builds the concrete Rust walk wired with its parser, notes codec, and measuring kit.
pub(crate) fn build_worker<I>(
    instruments: I,
    language: impl ryo_language::walk::interface::LanguageServicePort + Send + Sync + 'static,
    view: impl crate::domain::file_view::interface::FileViewServicePort + Clone + Send + Sync + 'static,
    elements: impl ryo_language::ElementReads + Copy + Send + Sync + 'static,
    cells: impl ryo_language::Cells + Copy + Send + Sync + 'static,
    scopes: impl crate::domain::scopes::interface::Scopes + Copy + Send + Sync + 'static,
) -> RustWalk<
    RustWalkPorts<
        impl SyntaxOutboundPort,
        impl NotesPort,
        I,
        impl ryo_language::walk::interface::LanguageServicePort,
        impl crate::domain::file_view::interface::FileViewServicePort + Send + Sync,
        impl crate::domain::mention::interface::MentionServicePort + Send + Sync,
        impl crate::domain::file_view::interface::RelationReadersServicePort<I> + Send + Sync,
    >,
>
where
    I: Instruments,
{
    RustWalk {
        ports: WalkPorts {
            builders: ryo_language::BuildersService,
            expansion_marks: ryo_language::ExpansionMarksService,
            roles: FieldsService,
            files: view.clone(),
            model: crate::domain::model::service::ModelService,
            fields: FieldsService.classifier(instruments.clone()),
            mentions: crate::domain::mention::factory::new(
                instruments.clone(),
                view.clone(),
                elements,
                cells,
                scopes,
            ),
            readers: relation_readers(instruments.clone(), view, elements, cells, scopes),
            language,
            syntax: crate::outbound::syntax::adapters::ra_ap_syntax::factory::new(
                OpaqueMacros(&OPAQUE_MACROS),
                instruments.clone(),
            ),
            notes: WalkNotes {
                facts: note_extractor(instruments.clone()),
                codec: postcard(instruments.clone()),
            },
            instruments,
        },
    }
}

/// Builds the concrete Rust project reader wired with its outbound adapters and measuring kit.
pub(crate) fn build_project<I>(
    instruments: I,
    files: impl ryo_language::Files + Send + Sync + 'static,
) -> ProjectContract<impl ProjectPorts, impl crate::domain::link_state::interface::LinkState>
where
    I: Instruments,
{
    let listing = crate::domain::link_state::service::LinkStateService::new(instruments.clone());
    ProjectContract::new(
        RustProjectPorts {
            indexer: package_index(instruments.clone()),
            selector: CargoSelection::new(instruments.clone()),
            paths: PathsService,
            links: LinksService,
            platforms: platform_batch(instruments.clone()),
            context: ProjectContextService,
            package_reader: package_reader(instruments.clone()),
            merger: link_merger(instruments.clone()),
            manifest_roles: crate::domain::manifests::factory::new(instruments.clone(), files),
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

/// Registers Rust's concrete walk and project reader with `registrar`.
///
/// # Errors
///
/// Returns `FixedNamesError` if Rust's fixed vocabulary contains an empty or duplicate entry.
pub fn new<I, D, R>(
    instruments: I,
    dependencies: D,
    dictionaries: impl ryo_language::Dictionaries<Instruments = I>,
    registrar: &mut R,
) -> Result<R::Registered, ryo_language::FixedNamesError>
where
    I: Instruments,
    D: ryo_language::Files + Send + Sync + 'static,
    R: ryo_language::LanguageRegistration<I>,
{
    let walk = build_walk(instruments.clone(), crate::domain::language::factory::new);
    let project = build_project(instruments.clone(), dependencies);
    ryo_language::link!(
        crate::domain::language::constants::NAME,
        walk: walk,
        project: project,
        manifests: crate::inbound::use_cases::project::use_case::RustManifests,
        dictionaries: dictionaries,
        instruments: instruments,
        register: registrar,
    )
}
