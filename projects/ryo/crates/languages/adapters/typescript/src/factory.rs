//! Link or register this provider with caller-supplied dependencies.
use crate::domain::catalogs::interface::Catalogs;
use crate::domain::catalogs::service::CatalogsService;
use crate::domain::catalogs::types::{CatalogResolver, RequirementReader};
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::language::constants::NAME;
use crate::domain::links::interface::Links;
use crate::domain::links::service::LinksService;
use crate::domain::links::types::{LinkResolver, Linked};
use crate::domain::manifests::interface::ManifestsServicePort;
use crate::domain::model::interface::ModelServicePort;
use crate::domain::packages::interface::PackagesServicePort;
use crate::domain::relations::collections::relations as rows;
use crate::domain::syntax_reading::interface::SyntaxReadingServicePort;
use crate::inbound::use_cases::project;
use crate::inbound::use_cases::walk::readers::fills::interface::{
    Readers, RelationReadersServicePort,
};
use crate::inbound::use_cases::walk::use_case::EmbeddedReadersServicePort;
use crate::outbound::manifest_reading::adapters::{bun, npm, pnpm, tsconfig};
use crate::outbound::notes::adapters::postcard as notes_codec;
use crate::types::ProjectPorts;
use ryo_language::project::interface::ProjectUseCase;
use ryo_language::walk::interface::WalkProviderServicePort;
use ryo_language::{
    BoundWalkServicePort as _, Cells as CellsPort, Decoded, DiagnosticRows, Dictionaries,
    FilesServicePort, FixedNamesError, FlowRoles, Instruments, Keys as KeysPort,
    LanguageRegistration, NoPerFileProject, ProjectContextServicePort, ProjectDependencies,
    TextRoles, TreeLookup, Trees, WalkDependenciesServicePort, WalkFactoryServicePort,
};

/// Bind the selected inputs once and construct a walk for each reader.
pub(crate) fn build_walk<I, D, Words, Lookup, Cells, Text, Keys, Flow, Decoder, Diagnostics>(
    instruments: I,
    dependencies: D,
) -> impl WalkFactoryServicePort<
    Worker: WalkProviderServicePort<Instruments = I> + EmbeddedReadersServicePort,
>
where
    I: Instruments,
    D: WalkDependenciesServicePort<I>,
    D::Worker: Fn(I) -> TextRoles<Words, Lookup, Cells, Text, Diagnostics, FlowRoles<Keys, Flow, Decoder>>
        + Send
        + Sync
        + 'static,
    Words: Dictionaries<Instruments = I>,
    Lookup: TreeLookup,
    Cells: CellsPort + Clone + Send + Sync + 'static,
    Text: Trees + Send + Sync + 'static,
    Keys: KeysPort + Clone + Send + Sync + 'static,
    Decoder: Decoded + Clone + Send + Sync + 'static,
    Flow: Trees + Send + Sync + 'static,
    Diagnostics: DiagnosticRows + Clone + Send + Sync + 'static,
{
    let selected = D::Bound::from((
        dependencies,
        (
            crate::outbound::syntax::adapters::oxc_parser::factory::new,
            crate::domain::language::factory::new,
            crate::domain::syntax::factory::new,
            crate::inbound::use_cases::walk::readers::fills::factory::new,
            (
                crate::outbound::embedded::adapters::vue::factory::new,
                crate::outbound::embedded::adapters::svelte::factory::new,
            ),
            crate::outbound::notes::adapters::postcard::factory::new,
            crate::domain::file_view::factory::new,
            crate::domain::syntax_reading::factory::new,
            crate::domain::fields::factory::new,
            crate::domain::model::factory::new,
            crate::domain::field_placing::factory::new,
            crate::domain::field_holding::factory::new,
            crate::domain::numbered_fields::factory::new,
            crate::domain::fact_notes::factory::new,
            build_readers,
        ),
    ));
    move || crate::inbound::use_cases::walk::factory::new(instruments.clone(), selected.parts())
}

/// Bind the readers shared by every file visited on this worker.
pub(crate) fn build_readers<I, Words, V, S, M, K>(
    instruments: &I,
    dictionaries: Words,
    (views, syntax): (V, S),
    model: M,
    keys: K,
) -> impl RelationReadersServicePort<I> + use<I, Words, V, S, M, K>
where
    I: Instruments,
    K: KeysPort + Clone + Send + Sync + 'static,
    M: ModelServicePort<Instruments = I>,
    V: FileViewServicePort<Instruments = I>,
    S: SyntaxReadingServicePort<Instruments = I>,
    Words: Dictionaries<Instruments = I>,
{
    let kit = || instruments.clone();
    let view = || views.clone();
    let tree = || syntax.clone();
    let assembly = crate::domain::word_assembly::factory::new(kit(), dictionaries);
    let names = crate::domain::name_facts::factory::new(kit(), view(), tree(), assembly.clone());
    let facts = || names.clone();
    let scopes = crate::domain::scopes::factory::new(kit(), view(), tree(), facts());
    let bindings = crate::domain::bindings::factory::new(kit(), tree(), facts(), scopes.clone());
    let arguments =
        crate::domain::call_argument_reader::factory::new(kit(), view(), tree(), facts());
    let imports =
        crate::domain::imports::factory::new(kit(), view(), tree(), facts(), scopes.clone());
    let prologues = crate::domain::prologues::factory::new(kit(), view(), tree(), facts());
    let shapes = crate::domain::expression_shapes::factory::new(
        kit(),
        view(),
        tree(),
        facts(),
        model.clone(),
        keys,
    );
    let decorations =
        crate::domain::decorations::factory::new(kit(), view(), tree(), facts(), assembly.clone());
    let visibilities =
        crate::domain::visibilities::factory::new(kit(), view(), tree(), facts(), assembly);
    let resolutions =
        crate::domain::resolutions::factory::new(kit(), view(), tree(), facts(), bindings.clone());
    let patterns = crate::domain::patterns::factory::new(kit(), view(), tree());
    Readers {
        comment: rows::comment::factory::new(kit(), view(), facts()),
        numeric_literal: rows::numeric_literal::factory::new(kit(), tree()),
        string_literal: rows::string_literal::factory::new(
            kit(),
            view(),
            tree(),
            facts(),
            scopes.clone(),
        ),
        parameter: rows::parameter::factory::new(kit(), facts()),
        call_argument: rows::call_argument::factory::new(kit(), arguments),
        function: rows::function::factory::new(kit(), scopes.clone()),
        compiler_feature: rows::compiler_feature::factory::new(kit(), view(), tree()),
        decorates: rows::decorates::factory::new(kit(), decorations),
        static_import: rows::static_import::factory::new(kit(), imports),
        defines: rows::defines::factory::new(kit(), view(), tree(), facts(), bindings.clone()),
        reference: rows::reference::factory::new(kit(), view(), tree(), facts(), scopes.clone()),
        scope: rows::scope::factory::new(kit(), scopes.clone()),
        annotates: rows::annotates::factory::new(kit(), facts()),
        assigns: rows::assigns::factory::new(kit(), view(), facts(), scopes.clone()),
        directive: rows::directive::factory::new(kit(), prologues),
        static_call: rows::static_call::factory::new(
            kit(),
            view(),
            tree(),
            facts(),
            scopes.clone(),
        ),
        visibility: rows::visibility::factory::new(kit(), visibilities),
        inherits: rows::inherits::factory::new(kit(), facts()),
        expression_shape: rows::expression_shape::factory::new(kit(), shapes),
        resolves: rows::resolves::factory::new(kit(), resolutions),
        binding_read: rows::binding_read::factory::new(
            kit(),
            view(),
            tree(),
            names,
            scopes.clone(),
            bindings.clone(),
        ),
        binding_use: rows::binding_use::factory::new(kit(), view(), tree(), scopes, bindings),
        syntax_error: rows::syntax_error::factory::new(kit(), view()),
        flow_block: rows::flow_block::factory::new(kit()),
        flow_edge: rows::flow_edge::factory::new(kit(), tree()),
        flow_member: rows::flow_member::factory::new(kit(), view()),
        flow_step: rows::flow_step::factory::new(kit(), view(), syntax),
        pattern_syntax: rows::pattern_syntax::factory::new(kit(), patterns.clone()),
        pattern_child: rows::pattern_child::factory::new(kit(), patterns.clone()),
        pattern_parse: rows::pattern_parse::factory::new(kit(), patterns),
        source_location: rows::source_location::factory::new(kit(), views, model),
    }
}

/// Builds the concrete TypeScript project reader wired with its manifest readers and notes codec.
pub(crate) fn build_project<I, F, C>(
    instruments: I,
    dependencies: ProjectDependencies<F, C>,
) -> impl ProjectUseCase<Derived = Linked, PerFile = NoPerFileProject>
where
    I: Instruments,
    F: FilesServicePort + Send + Sync + 'static,
    C: ProjectContextServicePort + Send + Sync + 'static,
{
    let manifests = crate::domain::manifests::factory::new(instruments.clone());
    let packages = crate::domain::packages::factory::new(instruments.clone(), manifests.clone());
    project_reader(instruments, dependencies, manifests, packages)
}

/// Bind the selected manifest policies to all adapters and the project use case.
pub(crate) fn project_reader<I, F, C>(
    instruments: I,
    dependencies: ProjectDependencies<F, C>,
    manifests: impl ManifestsServicePort<Instruments = I>,
    packages: impl PackagesServicePort<Instruments = I>,
) -> impl ProjectUseCase<Derived = Linked, PerFile = NoPerFileProject>
where
    I: Instruments,
    F: FilesServicePort + Send + Sync + 'static,
    C: ProjectContextServicePort + Send + Sync + 'static,
{
    let requirements = RequirementReader {
        packages: packages.clone(),
    };
    let catalogs: <CatalogsService as Catalogs>::Resolver<I, _, _> = CatalogResolver {
        requirements: requirements.clone(),
        instruments: instruments.clone(),
        packages: packages.clone(),
    };
    let links: <LinksService as Links>::Resolver<I, _> = LinkResolver {
        instruments: instruments.clone(),
        links: LinksService,
        packages: packages.clone(),
    };
    project::factory::new(
        instruments.clone(),
        ProjectPorts {
            files: dependencies.files,
            manifests,
            packages: packages.clone(),
            catalogs,
            links,
            context: dependencies.context,
            npm: npm::factory::new(
                instruments.clone(),
                packages.clone(),
                CatalogsService,
                requirements,
            ),
            pnpm: pnpm::factory::new(instruments.clone(), packages.clone(), CatalogsService),
            bun: bun::factory::new(instruments.clone(), CatalogsService),
            tsconfig: tsconfig::factory::new(instruments.clone(), packages),
            notes: notes_codec::factory::new(instruments),
        },
    )
}

/// Registers TypeScript's concrete walk and project reader with `registrar`.
///
/// # Errors
///
/// Returns `FixedNamesError` if TypeScript's fixed vocabulary contains an empty or duplicate entry.
pub fn new<I, F, C, R, D, Words, Lookup, Cells, Text, Keys, Flow, Decoder, Diagnostics>(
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
    D::Worker: Fn(I) -> TextRoles<Words, Lookup, Cells, Text, Diagnostics, FlowRoles<Keys, Flow, Decoder>>
        + Send
        + Sync
        + 'static,
    Words: Dictionaries<Instruments = I>,
    Lookup: TreeLookup,
    Cells: CellsPort + Clone + Send + Sync + 'static,
    Text: Trees + Send + Sync + 'static,
    Keys: KeysPort + Clone + Send + Sync + 'static,
    Decoder: Decoded + Clone + Send + Sync + 'static,
    Flow: Trees + Send + Sync + 'static,
    Diagnostics: DiagnosticRows + Clone + Send + Sync + 'static,
    R: LanguageRegistration<I>,
{
    let project_inputs = dependencies.project();
    let walk = build_walk(instruments.clone(), dependencies);
    let project = build_project(instruments.clone(), project_inputs);
    ryo_language::link!(
        NAME,
        walk: walk,
        project: project,
        manifests: crate::types::TypeScriptManifests,
        dictionaries: dictionaries,
        instruments: instruments,
        register: registrar,
    )
}
