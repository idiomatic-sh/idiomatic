//! Link or register this provider with caller-supplied dependencies.

use crate::domain::bindings::service::BindingsService;
use crate::domain::conditions::service::ConditionsService;
use crate::domain::declarations::service::DeclarationsService;
use crate::domain::dependencies::interface::ReadDeclarations as _;
use crate::domain::links::interface::MergeLinks as _;
use crate::domain::links::{service::LinksService, types::LinkMerger};
use crate::domain::numeric_literals;
use crate::domain::package_index::service::PackageIndexService;
use crate::domain::packages::interface::ReadPackages as _;
use crate::domain::packages::service::PackagesService;
use crate::domain::packages::types::PackageReader;
use crate::domain::paths::{interface::SelectProject as _, service::PathsService};
use crate::domain::relations::collections::relations;
use crate::domain::rust_targets::interface::DiscoverTargets as _;
use crate::domain::{attribute_paths, imports, resolutions, string_literals, visibilities};
use crate::domain::{
    bindings::service::BindingWriter, declarations::service::DeclarationWriter,
    scopes::service::ScopeWriter,
};
use crate::domain::{references, rust_shapes, syntax_rows};
use crate::inbound::use_cases::project;
use crate::inbound::use_cases::walk::readers::fills::interface::RelationReadersServicePort;
use crate::types::RustProjectInputs;
use ryo_language::{BoundWalkServicePort as _, TextRoles, WalkDependenciesServicePort};
use ryo_language::{Instruments, RootPath};

/// Lend shape construction only the worker's derived spelling operation.
fn shape_words(
    view: impl crate::domain::file_view::interface::FileViewServicePort,
) -> impl Fn(
    &mut ryo_language::Symbols,
    ryo_language::ByteSlice<'_>,
    ryo_language::NameText<'_>,
) -> ryo_language::Symbol {
    move |symbols, source, text| view.intern_derived(symbols, source, text)
}

/// Build all readers once, before a worker visits any files.
pub(crate) fn build_readers<I, E, C, S, D, R, N, H, M>(
    kit: I,
    view: impl crate::domain::file_view::interface::FileViewServicePort + Clone + Send + Sync + 'static,
    crate::types::RustReaderInputs {
        elements,
        cells,
        scopes,
        decoded,
        refinements,
        names,
        index,
        model,
    }: crate::types::RustReaderInputs<E, C, S, D, R, N, H, M>,
) -> impl RelationReadersServicePort<I>
where
    I: Instruments,
    E: ryo_language::ElementReads + Copy + Send + Sync + 'static,
    C: ryo_language::Cells + Copy + Send + Sync + 'static,
    S: crate::domain::scopes::interface::ScopesServicePort + Clone + Send + Sync + 'static,
    D: ryo_language::Decoded + Clone + Send + Sync + 'static,
    R: crate::domain::refinements::interface::RefinementsServicePort<Instruments = I>
        + Clone
        + Send
        + Sync
        + 'static,
    N: ryo_language::Names + Clone + Send + Sync + 'static,
    H: ryo_language::ShapesServicePort + Send + Sync + 'static,
    M: crate::domain::model::interface::ModelServicePort + Send + Sync + 'static,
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
        crate::domain::declarations::types::DeclarationReaders {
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
    crate::inbound::use_cases::walk::readers::fills::interface::Readers {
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
) -> impl ryo_language::WalkFactoryServicePort<
    Worker: ryo_language::walk::interface::WalkProviderServicePort<
        Instruments = I,
        Scratch = crate::inbound::use_cases::walk::use_case::RustScratch,
    >,
>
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
            ryo_language::ExpansionRoles<
                Elements,
                Decoded,
                Symbols,
                Names,
                Builders,
                Marks,
                Shapes,
                Index,
            >,
        > + Send
        + Sync
        + 'static,
    Words: ryo_language::Dictionaries<Instruments = I>,
    Lookup: ryo_language::TreeLookup,
    Cells: ryo_language::Cells + Copy + Send + Sync + 'static,
    Elements: ryo_language::ElementReads + Copy + Send + Sync + 'static,
    Decoded: ryo_language::Decoded + Clone + Send + Sync + 'static,
    Symbols: ryo_language::SymbolTable + Clone + Send + Sync + 'static,
    Names: ryo_language::Names + Clone + Send + Sync + 'static,
    Builders: ryo_language::Builders + Send + Sync + 'static,
    Marks: ryo_language::ExpansionMarks + Send + Sync + 'static,
    Shapes: ryo_language::Shapes + Clone + Send + Sync + 'static,
    Index: ryo_language::ShapesServicePort + Send + Sync + 'static,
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
    dependencies: ryo_language::ProjectDependencies<F, C>,
) -> impl ryo_language::project::interface::ProjectUseCase<
    Derived = crate::domain::links::types::Linked,
    PerFile = ryo_language::NoPerFileProject,
>
where
    I: Instruments,
    F: ryo_language::FilesServicePort + Send + Sync + 'static,
    C: ryo_language::ProjectContextServicePort + Send + Sync + 'static,
{
    let listing = crate::domain::link_state::service::LinkStateService::new(instruments.clone());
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
    dictionaries: impl ryo_language::Dictionaries<Instruments = I>,
    registrar: &mut R,
) -> Result<R::Registered, ryo_language::FixedNamesError>
where
    I: Instruments,
    F: ryo_language::FilesServicePort + Send + Sync + 'static,
    C: ryo_language::ProjectContextServicePort + Send + Sync + 'static,
    D: WalkDependenciesServicePort<I>,
    D::Project: Fn() -> ryo_language::ProjectDependencies<F, C>,
    D::Worker: Fn(
            I,
        ) -> TextRoles<
            Words,
            Lookup,
            Cells,
            (),
            (),
            ryo_language::ExpansionRoles<
                Elements,
                Decoded,
                Symbols,
                Names,
                Builders,
                Marks,
                Shapes,
                Index,
            >,
        > + Send
        + Sync
        + 'static,
    Words: ryo_language::Dictionaries<Instruments = I>,
    Lookup: ryo_language::TreeLookup,
    Cells: ryo_language::Cells + Copy + Send + Sync + 'static,
    Elements: ryo_language::ElementReads + Copy + Send + Sync + 'static,
    Decoded: ryo_language::Decoded + Clone + Send + Sync + 'static,
    Symbols: ryo_language::SymbolTable + Clone + Send + Sync + 'static,
    Names: ryo_language::Names + Clone + Send + Sync + 'static,
    Builders: ryo_language::Builders + Send + Sync + 'static,
    Marks: ryo_language::ExpansionMarks + Send + Sync + 'static,
    Shapes: ryo_language::Shapes + Clone + Send + Sync + 'static,
    Index: ryo_language::ShapesServicePort + Send + Sync + 'static,
    R: ryo_language::LanguageRegistration<I>,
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
