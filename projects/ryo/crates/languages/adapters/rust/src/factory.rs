//! Link or register this provider with caller-supplied dependencies.
use crate::domain::bindings::service::{BindingWriter, BindingsService};
use crate::domain::conditions::interface::{Batch as _, Conditions};
use crate::domain::conditions::service::ConditionsService;
use crate::domain::declarations::service::{DeclarationWriter, DeclarationsService};
use crate::domain::declarations::types::DeclarationReaders;
use crate::domain::dependencies::interface::{Batch as _, Dependencies, ReadDeclarations as _};
use crate::domain::dependencies::service::DependenciesService;
use crate::domain::dependencies::types::DeclarationReader;
use crate::domain::fact_notes::service::FactNotesService;
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::link_state::service::LinkStateService;
use crate::domain::links::interface::{Links, MergeLinks as _};
use crate::domain::links::service::LinksService;
use crate::domain::links::types::{LinkMerger, Linked};
use crate::domain::model::interface::ModelServicePort;
use crate::domain::module_tree::service::ModuleTreeService;
use crate::domain::package_index::service::PackageIndexService;
use crate::domain::packages::interface::{Packages, ReadPackages as _};
use crate::domain::packages::service::PackagesService;
use crate::domain::packages::types::PackageReader;
use crate::domain::paths::interface::{Paths, SelectProject as _};
use crate::domain::paths::service::PathsService;
use crate::domain::refinements::interface::RefinementsServicePort;
use crate::domain::relations::collections::relations;
use crate::domain::rust_targets::interface::{Batch as _, DiscoverTargets as _, RustTargets};
use crate::domain::rust_targets::service::RustTargetsService;
use crate::domain::rust_targets::types::TargetDiscovery;
use crate::domain::scopes::interface::ScopesServicePort;
use crate::domain::scopes::service::ScopeWriter;
use crate::domain::workspaces::service::WorkspacesService;
use crate::domain::{
    attribute_paths, imports, numeric_literals, references, resolutions, rust_shapes,
    string_literals, syntax_rows, visibilities,
};
use crate::inbound::use_cases::project;
use crate::inbound::use_cases::walk::readers::fills::interface::{
    Readers, RelationReadersServicePort,
};
use crate::inbound::use_cases::walk::use_case::RustScratch;
use crate::types::{RustProjectInputs, RustReaderInputs};
use ryo_language::project::interface::ProjectUseCase;
use ryo_language::walk::interface::WalkProviderServicePort;
use ryo_language::{
    BoundWalkServicePort as _, Builders as BuildersPort, ByteSlice, Cells as CellsPort,
    Decoded as DecodedPort, Dictionaries, ElementReads, ExpansionMarks, ExpansionRoles,
    FilesServicePort, FixedNamesError, Instruments, LanguageRegistration, NameText,
    Names as NamesPort, NoPerFileProject, ProjectContextServicePort, ProjectDependencies, RootPath,
    Shapes as ShapesPort, ShapesServicePort, Symbol, SymbolTable, Symbols, TextRoles, TreeLookup,
    WalkDependenciesServicePort, WalkFactoryServicePort,
};

/// Lend shape construction only the worker's derived spelling operation.
fn shape_words(
    view: impl FileViewServicePort,
) -> impl Fn(&mut Symbols, ByteSlice<'_>, NameText<'_>) -> Symbol {
    move |symbols, source, text| view.intern_derived(symbols, source, text)
}

/// Build all readers once, before a worker visits any files.
pub(crate) fn build_readers<I, E, C, S, D, R, N, H, M>(
    kit: I,
    view: impl FileViewServicePort + Clone + Send + Sync + 'static,
    RustReaderInputs {
        elements,
        cells,
        scopes,
        decoded,
        refinements,
        names,
        index,
        model,
    }: RustReaderInputs<E, C, S, D, R, N, H, M>,
) -> impl RelationReadersServicePort<I>
where
    I: Instruments,
    E: ElementReads + Copy + Send + Sync + 'static,
    C: CellsPort + Copy + Send + Sync + 'static,
    S: ScopesServicePort + Clone + Send + Sync + 'static,
    D: DecodedPort + Clone + Send + Sync + 'static,
    R: RefinementsServicePort<Instruments = I> + Clone + Send + Sync + 'static,
    N: NamesPort + Clone + Send + Sync + 'static,
    H: ShapesServicePort + Send + Sync + 'static,
    M: ModelServicePort + Send + Sync + 'static,
{
    let recorder = || kit.clone();
    let file = || view.clone();
    let patterns = BindingsService;
    let parent = scopes.clone();
    let bindings = BindingWriter::new(recorder(), file(), elements, cells, patterns, parent);

    let references = references::factory::new(
        recorder(),
        file(),
        elements,
        cells,
        names.clone(),
        scopes.clone(),
    );
    let declaration_kinds = DeclarationsService;
    let declarations = DeclarationWriter::new(
        recorder(),
        file(),
        elements,
        cells,
        DeclarationReaders {
            syntax: declaration_kinds,
            references: references.clone(),
        },
        scopes.clone(),
        refinements,
    );
    let scope_rows = ScopeWriter::new(recorder(), file(), elements, cells, scopes.clone());
    let numbers =
        numeric_literals::factory::new(recorder(), file(), elements, cells, decoded.clone());
    let syntax = syntax_rows::factory::new(recorder(), file(), elements, cells);
    let intern = shape_words(file());

    let shapes = rust_shapes::factory::new(recorder(), elements, decoded.clone(), intern, index);
    let paths = attribute_paths::factory::new(recorder(), file(), elements, cells);
    let attrs = relations::attribute_path::factory::new(recorder(), paths);
    Readers {
        annotates: relations::annotates::factory::new(recorder(), bindings.clone()),
        assigns: relations::assigns::factory::new(recorder(), bindings.clone()),
        attribute_path: attrs,
        call_argument: relations::call_argument::factory::new(recorder(), references.clone()),
        comment: relations::comment::factory::new(recorder(), syntax.clone()),
        decorates: relations::decorates::factory::new(recorder(), references.clone()),
        defines: relations::defines::factory::new(recorder(), declarations.clone()),
        expression_shape: relations::expression_shape::factory::new(
            recorder(),
            file(),
            shapes,
            elements,
            cells,
        ),
        function: relations::function::factory::new(recorder(), scope_rows.clone()),
        inherits: relations::inherits::factory::new(recorder(), declarations),
        numeric_literal: relations::numeric_literal::factory::new(recorder(), numbers),
        parameter: relations::parameter::factory::new(recorder(), bindings),
        reference: relations::reference::factory::new(recorder(), references.clone()),
        resolves: relations::resolves::factory::new(
            recorder(),
            resolutions::factory::new(
                recorder(),
                file(),
                elements,
                cells,
                references.clone(),
                declaration_kinds,
            ),
        ),
        scope: relations::scope::factory::new(recorder(), scope_rows),
        source_location: relations::source_location::factory::new(
            recorder(),
            file(),
            model,
            elements,
            cells,
        ),
        static_call: relations::static_call::factory::new(recorder(), references.clone()),
        static_import: relations::static_import::factory::new(
            recorder(),
            imports::factory::new(
                recorder(),
                file(),
                elements,
                cells,
                scopes.clone(),
                references,
                names,
            ),
        ),
        string_literal: relations::string_literal::factory::new(
            recorder(),
            string_literals::factory::new(recorder(), file(), elements, cells, scopes, decoded),
        ),
        syntax_error: relations::syntax_error::factory::new(recorder(), syntax),
        visibility: relations::visibility::factory::new(
            recorder(),
            visibilities::factory::new(kit, view, elements, cells),
        ),
    }
}

/// Manifest dependency resolution selected by the Rust provider.
type CargoDeclarations =
    <DependenciesService as Dependencies>::Reader<PathsService, ConditionsService>;
/// Workspace resolver bound to the project worker.
type CargoWorkspaces<I> = WorkspacesService<PathsService, CargoDeclarations, I>;
/// A complete Cargo package reader selected at the provider root.
pub(crate) type CargoReader<I> = <PackagesService as Packages>::Reader<
    I,
    PathsService,
    CargoWorkspaces<I>,
    <RustTargetsService as RustTargets>::Discovery<PathsService>,
    CargoDeclarations,
>;

/// Bind manifest dependency discovery.
pub(crate) fn declarations() -> CargoDeclarations {
    DeclarationReader::new(PathsService, ConditionsService)
}

/// Bind Cargo workspace membership and input selection.
pub(crate) fn workspaces<I>(kit: I) -> CargoWorkspaces<I>
where
    I: Instruments,
{
    WorkspacesService::new(PathsService, declarations(), kit)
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
        TargetDiscovery::new(PathsService),
        declarations(),
    )
}

/// Platform requests fulfilled on the project worker.
pub(crate) type CargoPlatforms<I> = <ConditionsService as Conditions>::Batch<I, PathsService>;
/// Bind Cargo platform lookup to the project's path and measurement services.
pub(crate) fn platform_batch<I>(kit: I) -> CargoPlatforms<I>
where
    I: Instruments,
{
    CargoPlatforms::new(PathsService, kit)
}

/// External dependency bindings for the project worker.
type CargoBatch<I> = <DependenciesService as Dependencies>::Batch<I, RustTargetsService>;

/// Resolve Cargo renames with the same crate naming rules as target discovery.
pub(crate) fn dependency_batch<I>(kit: I) -> CargoBatch<I>
where
    I: Instruments,
{
    CargoBatch::new(RustTargetsService, kit)
}

/// Project request selector for the provider's repository path conventions.
pub(crate) type CargoSelection<I> = <PathsService as Paths>::Selector<I>;

/// Provider-owned enumeration of retained Cargo targets.
type CargoTargets<I> = <RustTargetsService as RustTargets>::Batch<I, PathsService>;
/// Bind Cargo target enumeration to the repository path conventions.
pub(crate) fn target_batch<I>(kit: I) -> CargoTargets<I>
where
    I: Instruments,
{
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
pub(crate) type CargoLinker<I> = <LinksService as Links>::Merger<
    I,
    FactNotesService<I>,
    PathsService,
    CargoBatch<I>,
    CargoIndex<I>,
    ModuleTreeService<I, PathsService>,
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
        ModuleTreeService::new(PathsService, kit.clone()),
        FactNotesService::new(kit.clone()),
        kit,
    )
}

/// Bind the selected inputs once and construct a walk for each reader.
pub(crate) fn build_walk<
    I,
    D,
    Words,
    Lookup,
    Cells,
    Elements,
    Decoded,
    Symbols,
    Names,
    Builders,
    Marks,
    Shapes,
    Index,
>(
    instruments: I,
    dependencies: D,
) -> impl WalkFactoryServicePort<Worker: WalkProviderServicePort<Instruments = I, Scratch = RustScratch>>
where
    I: Instruments,
    D: WalkDependenciesServicePort<I>,
    D::Worker: Fn(
            I,
        ) -> TextRoles<
            Words,
            Lookup,
            Cells,
            (),
            (),
            ExpansionRoles<Elements, Decoded, Symbols, Names, Builders, Marks, Shapes, Index>,
        > + Send
        + Sync
        + 'static,
    Words: Dictionaries<Instruments = I>,
    Lookup: TreeLookup,
    Cells: CellsPort + Copy + Send + Sync + 'static,
    Elements: ElementReads + Copy + Send + Sync + 'static,
    Decoded: DecodedPort + Clone + Send + Sync + 'static,
    Symbols: SymbolTable + Clone + Send + Sync + 'static,
    Names: NamesPort + Clone + Send + Sync + 'static,
    Builders: BuildersPort + Send + Sync + 'static,
    Marks: ExpansionMarks + Send + Sync + 'static,
    Shapes: ShapesPort + Clone + Send + Sync + 'static,
    Index: ShapesServicePort + Send + Sync + 'static,
{
    let selected = D::Bound::from((
        dependencies,
        (
            crate::outbound::syntax::adapters::ra_ap_syntax::factory::new,
            crate::domain::language::factory::new,
            crate::domain::syntax::factory::new,
            crate::inbound::use_cases::walk::readers::fills::factory::new,
            crate::outbound::notes::adapters::postcard::factory::new,
            crate::domain::file_view::factory::new,
            crate::domain::fields::factory::new,
            crate::domain::labels::factory::new,
            crate::domain::model::factory::new,
            crate::domain::scopes::factory::new,
            crate::domain::mention::factory::new,
            crate::domain::refinements::factory::new,
            crate::domain::fact_extraction::factory::new,
            build_readers,
        ),
    ));
    move || crate::inbound::use_cases::walk::factory::new(instruments.clone(), selected.parts())
}

/// Builds the concrete Rust project reader wired with its outbound adapters and measuring kit.
pub(crate) fn build_project<I, F, C>(
    instruments: I,
    dependencies: ProjectDependencies<F, C>,
) -> impl ProjectUseCase<Derived = Linked, PerFile = NoPerFileProject>
where
    I: Instruments,
    F: FilesServicePort + Send + Sync + 'static,
    C: ProjectContextServicePort + Send + Sync + 'static,
{
    let listing = LinkStateService::new(instruments.clone());
    let repository_kit = instruments.clone();
    project::factory::new(
        RustProjectInputs {
            open_repository: move |root: &RootPath| {
                crate::outbound::repository::adapters::native::factory::new(
                    repository_kit.clone(),
                    root.clone(),
                )
            },
            indexer: package_index(instruments.clone()),
            selector: CargoSelection::new(instruments.clone()),
            paths: PathsService,
            links: LinksService,
            platforms: platform_batch(instruments.clone()),
            context: dependencies.context,
            package_reader: package_reader(instruments.clone()),
            merger: link_merger(instruments.clone()),
            manifest_roles: crate::domain::manifests::factory::new(
                instruments.clone(),
                dependencies.files,
            ),
            manifest: crate::outbound::manifest::adapters::toml::factory::new(instruments.clone()),
            matching: crate::outbound::pattern_matching::adapters::globset::factory::new(
                instruments.clone(),
            ),
            scheduler: crate::outbound::job_scheduling::adapters::rayon::factory::new(
                instruments.clone(),
            ),
            conditions: crate::outbound::conditions::adapters::cargo_platform::factory::new(
                instruments.clone(),
            ),
            notes: crate::outbound::notes::adapters::postcard::factory::new(instruments.clone()),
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
pub fn new<
    I,
    F,
    C,
    R,
    D,
    Words,
    Lookup,
    Cells,
    Elements,
    Decoded,
    Symbols,
    Names,
    Builders,
    Marks,
    Shapes,
    Index,
>(
    instruments: I,
    dependencies: D,
    dictionaries: impl Dictionaries<Instruments = I>,
    registrar: &mut R,
) -> Result<R::Registered, FixedNamesError>
where
    I: Instruments,
    F: FilesServicePort + Send + Sync + 'static,
    C: ProjectContextServicePort + Send + Sync + 'static,
    D: WalkDependenciesServicePort<I>,
    D::Project: Fn() -> ProjectDependencies<F, C>,
    D::Worker: Fn(
            I,
        ) -> TextRoles<
            Words,
            Lookup,
            Cells,
            (),
            (),
            ExpansionRoles<Elements, Decoded, Symbols, Names, Builders, Marks, Shapes, Index>,
        > + Send
        + Sync
        + 'static,
    Words: Dictionaries<Instruments = I>,
    Lookup: TreeLookup,
    Cells: CellsPort + Copy + Send + Sync + 'static,
    Elements: ElementReads + Copy + Send + Sync + 'static,
    Decoded: DecodedPort + Clone + Send + Sync + 'static,
    Symbols: SymbolTable + Clone + Send + Sync + 'static,
    Names: NamesPort + Clone + Send + Sync + 'static,
    Builders: BuildersPort + Send + Sync + 'static,
    Marks: ExpansionMarks + Send + Sync + 'static,
    Shapes: ShapesPort + Clone + Send + Sync + 'static,
    Index: ShapesServicePort + Send + Sync + 'static,
    R: LanguageRegistration<I>,
{
    let project_inputs = dependencies.project();
    let walk = build_walk(instruments.clone(), dependencies);
    let project = build_project(instruments.clone(), project_inputs);
    ryo_language::link!(
        crate::domain::language::constants::NAME,
        walk: walk,
        project: project,
        manifests: crate::types::RustManifests,
        dictionaries: dictionaries,
        instruments: instruments,
        register: registrar,
    )
}
