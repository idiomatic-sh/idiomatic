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
use crate::domain::syntax::constants::OPAQUE_MACROS;
use crate::domain::syntax::types::{OpaqueMacros, ParserScratch};
use crate::domain::{attribute_paths, imports, resolutions, string_literals, visibilities};
use crate::domain::{
    bindings::service::BindingWriter, declarations::service::DeclarationWriter,
    scopes::service::ScopeWriter,
};
use crate::domain::{references, rust_shapes, syntax_rows};
use crate::inbound::use_cases::project;
use crate::inbound::use_cases::walk;
use crate::inbound::use_cases::walk::readers::fills::{
    self,
    interface::{Readers, RelationReadersServicePort},
};
use crate::inbound::use_cases::walk::use_case::WalkNotes;
use crate::inbound::use_cases::walk::use_case::WalkPorts;
use crate::types::{RustProjectInputs, RustSyntaxInputs};
use ryo_language::walk::interface::SyntaxOutboundPort;
use ryo_language::{Instruments, ProjectInputsServicePort as _, RootPath};

/// Select preorder traversal for a Rust worker.
pub(crate) fn file_view<I>(
    instruments: I,
    dictionaries: impl ryo_language::Dictionaries<Instruments = I>,
    elements: impl ryo_language::ElementReads + Clone + Send + Sync,
) -> impl crate::domain::file_view::interface::FileViewServicePort + Clone + Send + Sync
where
    I: Instruments,
{
    crate::domain::file_view::factory::new(
        instruments,
        dictionaries,
        elements,
        ryo_language::SymbolTableService,
    )
}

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
pub(crate) fn relation_readers<I>(
    kit: I,
    view: impl crate::domain::file_view::interface::FileViewServicePort + Clone + Send + Sync + 'static,
    elements: impl ryo_language::ElementReads + Copy + Send + Sync + 'static,
    cells: impl ryo_language::Cells + Copy + Send + Sync + 'static,
    scopes: impl crate::domain::scopes::interface::Scopes + Copy + Send + Sync + 'static,
    decoded: impl ryo_language::Decoded + Clone + Send + Sync + 'static,
    refinements: impl crate::domain::refinements::interface::RefinementsServicePort<Instruments = I>
    + Clone
    + Send
    + Sync
    + 'static,
) -> impl RelationReadersServicePort<I>
where
    I: Instruments,
{
    let patterns = BindingsService;
    let bindings = BindingWriter::new(kit.clone(), view.clone(), elements, cells, patterns, scopes);
    let names = ryo_language::NamesService;
    let references =
        references::factory::new(kit.clone(), view.clone(), elements, cells, names, scopes);
    let declaration_kinds = DeclarationsService;
    let declarations = DeclarationWriter::new(
        kit.clone(),
        view.clone(),
        elements,
        cells,
        crate::domain::declarations::types::DeclarationReaders {
            syntax: declaration_kinds,
            references: references.clone(),
        },
        scopes,
        refinements,
    );
    let scope_rows = ScopeWriter::new(kit.clone(), view.clone(), elements, cells, scopes);
    let numbers =
        numeric_literals::factory::new(kit.clone(), view.clone(), elements, cells, decoded.clone());
    let syntax = syntax_rows::factory::new(kit.clone(), view.clone(), elements, cells);
    let intern = shape_words(view.clone());
    let index = ryo_language::factory::new(kit.clone()).shapes();
    let shapes = rust_shapes::factory::new(kit.clone(), elements, decoded.clone(), intern, index);
    Readers {
        annotates: relations::annotates::factory::new(kit.clone(), bindings.clone()),
        assigns: relations::assigns::factory::new(kit.clone(), bindings.clone()),
        attribute_path: relations::attribute_path::factory::new(
            kit.clone(),
            attribute_paths::factory::new(kit.clone(), view.clone(), elements, cells),
        ),
        call_argument: relations::call_argument::factory::new(kit.clone(), references.clone()),
        comment: relations::comment::factory::new(kit.clone(), syntax.clone()),
        decorates: relations::decorates::factory::new(kit.clone(), references.clone()),
        defines: relations::defines::factory::new(kit.clone(), declarations.clone()),
        expression_shape: relations::expression_shape::factory::new(
            kit.clone(),
            view.clone(),
            shapes,
            elements,
            cells,
        ),
        function: relations::function::factory::new(kit.clone(), scope_rows.clone()),
        inherits: relations::inherits::factory::new(kit.clone(), declarations),
        numeric_literal: relations::numeric_literal::factory::new(kit.clone(), numbers),
        parameter: relations::parameter::factory::new(kit.clone(), bindings),
        reference: relations::reference::factory::new(kit.clone(), references.clone()),
        resolves: relations::resolves::factory::new(
            kit.clone(),
            resolutions::factory::new(
                kit.clone(),
                view.clone(),
                elements,
                cells,
                references.clone(),
                declaration_kinds,
            ),
        ),
        scope: relations::scope::factory::new(kit.clone(), scope_rows),
        source_location: relations::source_location::factory::new(
            kit.clone(),
            view.clone(),
            crate::domain::model::service::RustLineIndex::new(kit.clone()),
            elements,
            cells,
        ),
        static_call: relations::static_call::factory::new(kit.clone(), references.clone()),
        static_import: relations::static_import::factory::new(
            kit.clone(),
            imports::factory::new(
                kit.clone(),
                view.clone(),
                elements,
                cells,
                scopes,
                references,
                names,
            ),
        ),
        string_literal: relations::string_literal::factory::new(
            kit.clone(),
            string_literals::factory::new(
                kit.clone(),
                view.clone(),
                elements,
                cells,
                scopes,
                decoded,
            ),
        ),
        syntax_error: relations::syntax_error::factory::new(kit.clone(), syntax),
        visibility: relations::visibility::factory::new(
            kit.clone(),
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
fn build_walk<I, L>(
    instruments: I,
    dictionaries: impl ryo_language::Dictionaries<Instruments = I>,
    lookup: impl ryo_language::TreeLookup,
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
            crate::types::RustLanguageInputs {
                lookup: lookup.clone(),
                language: language(instruments.clone()),
            },
            file_view(instruments.clone(), dictionaries.clone(), elements),
            elements,
            ryo_language::CellsService,
            crate::domain::scopes::service::ScopesService,
            ryo_language::DecodedService,
        )
    }
}

/// Builds the concrete Rust walk wired with its parser, notes codec, and measuring kit.
pub(crate) fn build_worker<I>(
    instruments: I,
    language_inputs: crate::types::RustLanguageInputs<
        impl ryo_language::TreeLookup,
        impl ryo_language::walk::interface::LanguageServicePort + Send + Sync + 'static,
    >,
    view: impl crate::domain::file_view::interface::FileViewServicePort + Clone + Send + Sync + 'static,
    elements: impl ryo_language::ElementReads + Copy + Send + Sync + 'static,
    cells: impl ryo_language::Cells + Copy + Send + Sync + 'static,
    scopes: impl crate::domain::scopes::interface::Scopes + Copy + Send + Sync + 'static,
    decoded: impl ryo_language::Decoded + Clone + Send + Sync + 'static,
) -> impl ryo_language::walk::interface::WalkProviderServicePort<
    Instruments = I,
    Scratch = walk::use_case::RustScratch,
>
where
    I: Instruments,
{
    let (syntax, source_words) = crate::outbound::syntax::adapters::ra_ap_syntax::factory::new(
        OpaqueMacros(&OPAQUE_MACROS),
        instruments.clone(),
        decoded.clone(),
    );
    worker_with_syntax(
        instruments,
        language_inputs,
        view,
        elements,
        cells,
        scopes,
        RustSyntaxInputs {
            syntax,
            source_words,
            decoded,
        },
    )
}

/// Bind the selected syntax adapter to the same worker graph as the catalog readers.
pub(crate) fn worker_with_syntax<I>(
    instruments: I,
    crate::types::RustLanguageInputs { lookup, language }: crate::types::RustLanguageInputs<
        impl ryo_language::TreeLookup,
        impl ryo_language::walk::interface::LanguageServicePort + Send + Sync + 'static,
    >,
    view: impl crate::domain::file_view::interface::FileViewServicePort + Clone + Send + Sync + 'static,
    elements: impl ryo_language::ElementReads + Copy + Send + Sync + 'static,
    cells: impl ryo_language::Cells + Copy + Send + Sync + 'static,
    scopes: impl crate::domain::scopes::interface::Scopes + Copy + Send + Sync + 'static,
    RustSyntaxInputs {
        syntax,
        source_words,
        decoded,
    }: RustSyntaxInputs<
        impl SyntaxOutboundPort<I, Scratch = ParserScratch>,
        impl ryo_language::Decoded + Clone + Send + Sync + 'static,
    >,
) -> impl ryo_language::walk::interface::WalkProviderServicePort<
    Instruments = I,
    Scratch = walk::use_case::RustScratch,
>
where
    I: Instruments,
{
    let refinements = crate::domain::refinements::factory::new(instruments.clone());
    let readers = relation_readers(
        instruments.clone(),
        view.clone(),
        elements,
        cells,
        scopes,
        decoded.clone(),
        refinements,
    );
    let labels = crate::domain::labels::factory::new(instruments.clone());
    walk::factory::new(WalkPorts {
        builders: ryo_language::BuildersService,
        expansion_marks: ryo_language::ExpansionMarksService,
        files: view.clone(),
        model: crate::domain::model::service::ModelService,
        lookup,
        fields: crate::domain::fields::factory::new(instruments.clone(), labels),
        mentions: crate::domain::mention::factory::new(
            instruments.clone(),
            view,
            elements,
            cells,
            scopes,
        ),
        fills: fills::factory::new(instruments.clone(), readers),
        language,
        syntax,
        source_words,
        notes: WalkNotes {
            facts: crate::domain::fact_extraction::factory::new(
                instruments.clone(),
                elements,
                decoded,
            ),
            codec: crate::outbound::notes::adapters::postcard::factory::new(instruments.clone()),
        },
        instruments,
    })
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
pub fn new<I, F, C, R>(
    instruments: I,
    dependencies: ryo_language::ProjectDependencies<F, C>,
    dictionaries: impl ryo_language::Dictionaries<Instruments = I>,
    registrar: &mut R,
) -> Result<R::Registered, ryo_language::FixedNamesError>
where
    I: Instruments,
    F: ryo_language::FilesServicePort + Send + Sync + 'static,
    C: ryo_language::ProjectContextServicePort + Send + Sync + 'static,
    R: ryo_language::LanguageRegistration<I>,
{
    let walk = build_walk(
        instruments.clone(),
        dictionaries.clone(),
        ryo_language::FileTrees::lookup(registrar.trees()).clone(),
        crate::domain::language::factory::new,
    );
    let project = build_project(instruments.clone(), dependencies);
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
