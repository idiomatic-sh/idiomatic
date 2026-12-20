//! Link or register this provider with caller-supplied dependencies.
use crate::domain::bindings::interface::BindingsServicePort;
use crate::domain::conditions::interface::ConditionsServicePort as Platforms;
use crate::domain::declarations::interface::DeclarationsServicePort;
use crate::domain::declarations::types::DeclarationReaders;
use crate::domain::dependencies::interface::{
    BatchServicePort as Dependencies, DependenciesServicePort,
};
use crate::domain::fact_notes;
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::imports::types::ImportSpelling;
use crate::domain::link_state;
use crate::domain::links::interface::LinksServicePort;
use crate::domain::links::types::Linked;
use crate::domain::model::interface::ModelServicePort;
use crate::domain::model::types::ReadIndexes;
use crate::domain::navigation::interface::NavigationServicePort;
use crate::domain::package_index::interface::PackageIndexServicePort;
use crate::domain::packages::interface::PackagesServicePort;
use crate::domain::references::interface::ReferencesServicePort;
use crate::domain::refinements::interface::RefinementsServicePort;
use crate::domain::relations::collections::relations;
use crate::domain::rust_shapes::interface::RustShapesServicePort;
use crate::domain::rust_targets::interface::RustTargetsServicePort;
use crate::domain::scopes::interface::ScopesServicePort;
use crate::domain::structural_keys::interface::StructuralKeysServicePort as _;
use crate::domain::workspaces::interface::WorkspacesServicePort;
use crate::domain::{
    conditions, links, module_tree, package_index, paths, rust_targets, workspaces,
};
use crate::types::RustNameReaders;

use crate::domain::{
    attribute_paths, imports, numeric_literals, references, resolutions, rust_shapes,
    string_literals, syntax_rows, visibilities,
};
use crate::inbound::use_cases::project;
use crate::inbound::use_cases::walk::readers::fills::interface::{
    Readers, RelationReadersServicePort,
};
use crate::types::{RustProjectAdapters, RustProjectInputs, RustReaderInputs};
use ryo_language::CatalogServicePort;
use ryo_language::CellsServicePort as CellsPort;
use ryo_language::DescriptionServicePort;
use ryo_language::Instruments;
use ryo_language::InternServicePort as Dictionaries;
use ryo_language::NameText;
use ryo_language::Symbol;
use ryo_language::TreeLookupServicePort as TreeLookup;
use ryo_language::author::concepts::builders::interface::BuildersServicePort as BuildersPort;
use ryo_language::author::concepts::decoded::interface::DecodedServicePort as DecodedPort;
use ryo_language::author::concepts::element_reads::interface::ElementReadsServicePort as ElementReads;
use ryo_language::author::concepts::element_reads::types::Tree;
use ryo_language::author::concepts::expansion_marks::interface::ExpansionMarksServicePort as ExpansionMarks;
use ryo_language::author::concepts::files::interface::FilesServicePort;
use ryo_language::author::concepts::keys::interface::KeysServicePort;
use ryo_language::author::concepts::names::interface::NamesServicePort as NamesPort;
use ryo_language::author::concepts::project_context::interface::ProjectContextServicePort;
use ryo_language::author::concepts::shape_classes::interface::ShapeClassesServicePort as _;
use ryo_language::author::concepts::shapes::interface::ShapesServicePort as ShapesPort;
use ryo_language::author::concepts::shapes::interface::ShapesServicePort;
use ryo_language::author::concepts::shapes::types::ShapeExtent;
use ryo_language::author::concepts::symbol_table::interface::SymbolTableServicePort as SymbolTable;
use ryo_language::author::concepts::symbol_table::types::Symbols;
use ryo_language::author::errors::FixedNamesError;
use ryo_language::author::types::ByteSlice;
use ryo_language::author::types::ProjectDependencies;
use ryo_language::author::types::RootPath;
use ryo_language::connection::types::LanguageConnection;
use ryo_language::project::concepts::linked::interface::LinkedServicePort;
use ryo_language::project::concepts::provider::interface::ProviderServicePort as ProjectUseCase;
use ryo_language::project::concepts::provider::types::NoPerFileReader as NoPerFileProject;
use ryo_language::project::interface::ProjectServicePort;
use ryo_language::project::types::ExpansionRoles;
use ryo_language::project::types::TextRoles;
use ryo_language::walk::concepts::bound_walk::interface::BoundWalkServicePort as _;
use ryo_language::walk::concepts::numbered::interface::NumberedServicePort;
use ryo_language::walk::concepts::registrar::interface::RegistrarServicePort;

use ryo_language::walk::concepts::walk_factory::interface::WalkFactoryServicePort;
use ryo_language::walk::concepts::walk_provider::interface::WalkProviderServicePort;

/// Lend shape construction only the worker's derived spelling operation.
fn shape_words(
    view: impl FileViewServicePort,
) -> impl Fn(&mut Symbols, ByteSlice<'_>, NameText<'_>) -> Symbol {
    move |symbols, source, text| view.intern_derived(symbols, source, text)
}

/// Bind the common name, call, and declaration readers before registering relations.
fn name_readers<I, E, C, S, R, N, A>(
    kit: I,
    view: impl FileViewServicePort + Clone + Send + Sync + 'static,
    elements: E,
    cells: C,
    scopes: S,
    refinements: R,
    ImportSpelling { names, navigation }: ImportSpelling<N, A>,
) -> RustNameReaders<
    impl BindingsServicePort + Clone + Send + Sync + 'static,
    impl ReferencesServicePort + Clone + Send + Sync + 'static,
    impl DeclarationsServicePort + Clone + Send + Sync + 'static,
>
where
    I: Instruments,
    E: ElementReads + Clone + Send + Sync + 'static,
    C: CellsPort + Clone + Send + Sync + 'static,
    S: ScopesServicePort + Clone + Send + Sync + 'static,
    R: RefinementsServicePort<Instruments = I> + Clone + Send + Sync + 'static,
    N: NamesPort + Clone + Send + Sync + 'static,
    A: NavigationServicePort + Clone + Send + Sync + 'static,
{
    let recorder = || kit.clone();
    let file = || view.clone();
    let bindings = crate::domain::bindings::factory::new(
        recorder(),
        file(),
        elements.clone(),
        cells.clone(),
        navigation.clone(),
        scopes.clone(),
    );
    let references = references::factory::new(
        recorder(),
        file(),
        elements.clone(),
        cells.clone(),
        names.clone(),
        scopes.clone(),
        navigation.clone(),
    );
    let implementations = crate::domain::implementations::factory::new(
        recorder(),
        elements.clone(),
        navigation.clone(),
        names,
        ryo_language::author::concepts::notes::factory::new(recorder()),
    );
    let declarations = crate::domain::declarations::factory::new(
        kit,
        view,
        elements,
        cells,
        DeclarationReaders {
            bindings: bindings.clone(),
            implementations,
            navigation,
            references: references.clone(),
        },
        scopes,
        refinements,
    );

    RustNameReaders {
        bindings,
        references,
        declarations,
    }
}

/// Bind structural keys and create a selected shape session for each file.
fn shape_reader<I, E, D, H, K>(
    kit: I,
    view: impl FileViewServicePort + Send + Sync + 'static,
    elements: E,
    decoded: D,
    index: H,
    keys: K,
) -> impl RustShapesServicePort + Send + Sync + 'static
where
    I: Instruments,
    E: ElementReads + Clone + Send + Sync + 'static,
    D: DecodedPort + Clone + Send + Sync + 'static,
    K: KeysServicePort + Clone + Send + Sync + 'static,
    H: ShapesServicePort + Clone + Send + Sync + 'static,
{
    let recorder = || kit.clone();
    let intern = shape_words(view);

    let rules = crate::domain::structural_keys::factory::new(
        recorder(),
        elements.clone(),
        decoded,
        intern,
        index.clone(),
    );
    let reads = elements;
    let probe = recorder();
    rust_shapes::factory::new(
        kit,
        index,
        move |tree: &Tree<'_>, indexes: &ReadIndexes, symbols: &mut Symbols| {
            let mut session = ryo_language::author::concepts::shape_classes::factory::new(
                probe.clone(),
                keys.clone(),
                reads.clone(),
                |at, key| rules.build(tree, symbols, at, key),
            );
            session.prepare_shapes(&indexes.shapes, tree.elements, ShapeExtent::OwnTree)
        },
    )
}

/// Build all readers once, before a worker visits any files.
pub(crate) fn build_readers<I, E, C, S, D, R, N, H, M, A, K>(
    kit: I,
    view: impl FileViewServicePort + Clone + Send + Sync + 'static,
    RustReaderInputs {
        elements,
        cells,
        scopes,
        decoded,
        refinements,
        names,
        shapes: index,
        navigation,
        keys,
        model,
    }: RustReaderInputs<E, C, S, D, R, N, H, A, K, M>,
) -> impl RelationReadersServicePort<I>
where
    I: Instruments,
    E: ElementReads + Clone + Send + Sync + 'static,
    C: CellsPort + Clone + Send + Sync + 'static,
    S: ScopesServicePort + Clone + Send + Sync + 'static,
    D: DecodedPort + Clone + Send + Sync + 'static,
    R: RefinementsServicePort<Instruments = I> + Clone + Send + Sync + 'static,
    N: NamesPort + Clone + Send + Sync + 'static,
    A: NavigationServicePort + Clone + Send + Sync + 'static,
    K: KeysServicePort + Clone + Send + Sync + 'static,
    H: ShapesServicePort + Clone + Send + Sync + 'static,
    M: ModelServicePort + Send + Sync + 'static,
{
    let recorder = || kit.clone();
    let file = || view.clone();
    let read = || elements.clone();
    let encode = || cells.clone();
    let spelling = || ImportSpelling {
        names: names.clone(),
        navigation: navigation.clone(),
    };
    let RustNameReaders {
        bindings,
        references,
        declarations,
    } = name_readers(
        recorder(),
        file(),
        read(),
        encode(),
        scopes.clone(),
        refinements,
        spelling(),
    );
    let numbers =
        numeric_literals::factory::new(recorder(), file(), read(), encode(), decoded.clone());
    let syntax = syntax_rows::factory::new(recorder(), file(), read(), encode());
    let shapes = shape_reader(recorder(), file(), read(), decoded.clone(), index, keys);
    let paths = attribute_paths::factory::new(
        recorder(),
        file(),
        read(),
        encode(),
        navigation.clone(),
        names.clone(),
    );
    let attrs = relations::attribute_path::factory::new(recorder(), paths);
    let expression_shape =
        relations::expression_shape::factory::new(recorder(), file(), shapes, read(), encode());
    let source_location =
        relations::source_location::factory::new(recorder(), file(), model, read(), encode());
    Readers {
        annotates: relations::annotates::factory::new(recorder(), bindings.clone()),
        assigns: relations::assigns::factory::new(recorder(), bindings.clone()),
        attribute_path: attrs,
        call_argument: relations::call_argument::factory::new(recorder(), references.clone()),
        comment: relations::comment::factory::new(recorder(), syntax.clone()),
        decorates: relations::decorates::factory::new(recorder(), references.clone()),
        defines: relations::defines::factory::new(recorder(), declarations.clone()),
        expression_shape,
        function: relations::function::factory::new(recorder(), scopes.clone()),
        inherits: relations::inherits::factory::new(recorder(), declarations.clone()),
        numeric_literal: relations::numeric_literal::factory::new(recorder(), numbers),
        parameter: relations::parameter::factory::new(recorder(), bindings),
        reference: relations::reference::factory::new(recorder(), references.clone()),
        resolves: relations::resolves::factory::new(
            recorder(),
            resolutions::factory::new(
                recorder(),
                file(),
                read(),
                encode(),
                references.clone(),
                declarations.clone(),
                navigation.clone(),
            ),
        ),
        scope: relations::scope::factory::new(recorder(), scopes.clone()),
        source_location,
        static_call: relations::static_call::factory::new(recorder(), references.clone()),
        static_import: relations::static_import::factory::new(
            recorder(),
            imports::factory::new(
                recorder(),
                file(),
                read(),
                encode(),
                scopes.clone(),
                references,
                spelling(),
            ),
        ),
        string_literal: relations::string_literal::factory::new(
            recorder(),
            string_literals::factory::new(
                recorder(),
                file(),
                read(),
                encode(),
                scopes,
                decoded,
                navigation.clone(),
            ),
        ),
        syntax_error: relations::syntax_error::factory::new(recorder(), syntax),
        visibility: relations::visibility::factory::new(
            recorder(),
            visibilities::factory::new(kit, view, elements, cells, navigation, names, declarations),
        ),
    }
}

/// Bind Cargo declarations to the worker's path and platform policies.
pub(crate) fn declarations(kit: impl Instruments) -> impl DependenciesServicePort + Send + Sync {
    crate::domain::dependencies::factory::new(
        paths::factory::new(kit.clone()),
        platform_batch(kit.clone()),
        target_batch(kit.clone()),
        kit,
    )
}

/// Bind Cargo workspace membership and input selection.
pub(crate) fn workspaces(kit: impl Instruments) -> impl WorkspacesServicePort + Send + Sync {
    workspaces::factory::new(
        paths::factory::new(kit.clone()),
        declarations(kit.clone()),
        kit,
    )
}

/// Bind the worker and its package discovery collaborators.
pub(crate) fn package_reader(kit: impl Instruments) -> impl PackagesServicePort + Send + Sync {
    crate::domain::packages::factory::new(
        paths::factory::new(kit.clone()),
        workspaces(kit.clone()),
        target_batch(kit.clone()),
        declarations(kit.clone()),
        kit,
    )
}

/// Bind Cargo platform lookup to the project's path and measurement services.
pub(crate) fn platform_batch(kit: impl Instruments) -> impl Platforms + Send + Sync {
    conditions::factory::new(paths::factory::new(kit.clone()), kit)
}

/// Resolve renames with the same crate naming rules as target discovery.
pub(crate) fn dependency_batch(kit: impl Instruments) -> impl Dependencies + Send + Sync {
    declarations(kit)
}

/// Bind Cargo target enumeration to the repository path conventions.
pub(crate) fn target_batch(kit: impl Instruments) -> impl RustTargetsServicePort + Send + Sync {
    rust_targets::factory::new(paths::factory::new(kit.clone()), kit)
}

/// Choose repository paths and target enumeration once per indexer.
pub(crate) fn package_index(kit: impl Instruments) -> impl PackageIndexServicePort + Send + Sync {
    package_index::factory::new(
        paths::factory::new(kit.clone()),
        target_batch(kit.clone()),
        kit,
    )
}

/// Bind module traversal and link resolution to the project worker's recorder.
pub(crate) fn link_merger(kit: impl Instruments) -> impl LinksServicePort + Send + Sync {
    links::factory::new(
        paths::factory::new(kit.clone()),
        dependency_batch(kit.clone()),
        package_index(kit.clone()),
        module_tree::factory::new(paths::factory::new(kit.clone()), kit.clone()),
        fact_notes::factory::new(kit.clone()),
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
) -> impl WalkFactoryServicePort<Worker: WalkProviderServicePort<Instruments = I>>
where
    I: Instruments,
    D: Fn(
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
    Cells: CellsPort + Clone + Send + Sync + 'static,
    Elements: ElementReads + Clone + Send + Sync + 'static,
    Decoded: DecodedPort + Clone + Send + Sync + 'static,
    Symbols: SymbolTable + Clone + Send + Sync + 'static,
    Names: NamesPort + Clone + Send + Sync + 'static,
    Builders: BuildersPort + Send + Sync + 'static,
    Marks: ExpansionMarks + Send + Sync + 'static,
    Shapes: ShapesPort + Clone + Send + Sync + 'static,
    Index: KeysServicePort + Clone + Send + Sync + 'static,
{
    let selected = ryo_language::walk::concepts::bound_walk::factory::new(
        instruments.clone(),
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
            crate::domain::navigation::factory::new,
            crate::domain::scopes::factory::new,
            crate::domain::mention::factory::new,
            crate::domain::refinements::factory::new,
            crate::domain::fact_extraction::factory::new,
            build_readers,
            crate::domain::buffers::factory::new,
        ),
    );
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
    let listing = link_state::factory::new(instruments.clone());
    let repository_kit = instruments.clone();
    project::factory::new(
        RustProjectInputs {
            indexer: package_index(instruments.clone()),
            paths: paths::factory::new(instruments.clone()),
            platforms: platform_batch(instruments.clone()),
            context: dependencies.context,
            package_reader: package_reader(instruments.clone()),
            links: link_merger(instruments.clone()),
            manifest_roles: crate::domain::manifests::factory::new(
                instruments.clone(),
                dependencies.files,
            ),
        },
        RustProjectAdapters {
            open_repository: move |root: &RootPath| {
                crate::outbound::repository::adapters::native::factory::new(
                    repository_kit.clone(),
                    root.clone(),
                )
            },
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
    ProjectSelection,
    WorkerPolicy,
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
    RegistrationWords,
    Encoder,
    Catalog,
    Description,
>(
    dependencies: D,
    dictionaries: RegistrationWords,
    cells: Encoder,
    catalog: Catalog,
    description: Description,
    registrar: &R,
) -> Result<
    LanguageConnection<
        impl NumberedServicePort
        + 'static
        + use<
            I,
            ProjectSelection,
            WorkerPolicy,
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
            RegistrationWords,
            Encoder,
            Catalog,
            Description,
        >,
        impl LinkedServicePort
        + 'static
        + use<
            I,
            ProjectSelection,
            WorkerPolicy,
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
            RegistrationWords,
            Encoder,
            Catalog,
            Description,
        >,
    >,
    FixedNamesError,
>
where
    Description: DescriptionServicePort + Send + Sync + 'static,
    Catalog: CatalogServicePort + Send + Sync + 'static,
    Encoder: CellsPort + Send + Sync + 'static,
    RegistrationWords: Dictionaries<Instruments = I>,
    I: Instruments,
    F: FilesServicePort + Send + Sync + 'static,
    C: ProjectContextServicePort + Send + Sync + 'static,
    D: ProjectServicePort<
            I,
            ProjectSelection,
            WorkerPolicy,
            Project = ProjectSelection,
            Worker = WorkerPolicy,
        >,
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
    Cells: CellsPort + Clone + Send + Sync + 'static,
    Elements: ElementReads + Clone + Send + Sync + 'static,
    Decoded: DecodedPort + Clone + Send + Sync + 'static,
    Symbols: SymbolTable + Clone + Send + Sync + 'static,
    Names: NamesPort + Clone + Send + Sync + 'static,
    Builders: BuildersPort + Send + Sync + 'static,
    Marks: ExpansionMarks + Send + Sync + 'static,
    Shapes: ShapesPort + Clone + Send + Sync + 'static,
    Index: KeysServicePort + Clone + Send + Sync + 'static,
    R: RegistrarServicePort,
{
    let project_inputs = dependencies.project();
    let selection = ProjectServicePort::into_worker(dependencies);
    let instruments = selection.instruments;
    let walk = build_walk(instruments.clone(), selection.worker);
    let project = build_project(instruments.clone(), project_inputs);
    ryo_language::link!(
        crate::domain::language::constants::NAME,
        walk: walk,
        project: project,
        manifests: crate::types::RustManifests,
        dictionaries: dictionaries,
        cells: cells,
        catalog: catalog,
        description: description,
        instruments: instruments,
        register: registrar,
    )
}
