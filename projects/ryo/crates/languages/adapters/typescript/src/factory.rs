//! Link or register this provider with caller-supplied dependencies.
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::language::constants::NAME;
use crate::domain::links::types::Linked;
use crate::domain::manifests::interface::ManifestsServicePort;
use crate::domain::model::interface::ModelServicePort;
use crate::domain::packages::interface::PackagesServicePort;
use crate::domain::relations::collections::relations as rows;
use crate::domain::syntax_reading::interface::SyntaxReadingServicePort;
use crate::inbound::use_cases::project;
use crate::inbound::use_cases::walk::readers::fills::interface::EmbeddedReadersServicePort;
use crate::inbound::use_cases::walk::readers::fills::interface::ReaderVocabulary;
use crate::inbound::use_cases::walk::readers::fills::interface::{
    Readers, RelationReadersServicePort,
};
use crate::outbound::manifest_reading::adapters::{bun, npm, pnpm, tsconfig};
use crate::outbound::notes::adapters::postcard as notes_codec;
use crate::types::ProjectPorts;
use ryo_language::CatalogServicePort;
use ryo_language::CellsServicePort as CellsPort;
use ryo_language::DescriptionServicePort;
use ryo_language::Instruments;
use ryo_language::InternServicePort as Dictionaries;
use ryo_language::TermsServicePort;
use ryo_language::TreeLookupServicePort as TreeLookup;
use ryo_language::author::concepts::decoded::interface::DecodedServicePort as Decoded;
use ryo_language::author::concepts::diagnostics::interface::DiagnosticsServicePort as DiagnosticRows;
use ryo_language::author::concepts::files::interface::FilesServicePort;
use ryo_language::author::concepts::flow::interface::FlowServicePort;
use ryo_language::author::concepts::keys::interface::KeysServicePort as KeysPort;
use ryo_language::author::concepts::project_context::interface::ProjectContextServicePort;
use ryo_language::author::concepts::source_trees::interface::SourceTreesServicePort as Trees;
use ryo_language::author::errors::FixedNamesError;
use ryo_language::author::types::ProjectDependencies;
use ryo_language::connection::types::LanguageConnection;
use ryo_language::project::concepts::linked::interface::LinkedServicePort;
use ryo_language::project::concepts::provider::interface::ProviderServicePort;
use ryo_language::project::concepts::provider::types::NoPerFileReader as NoPerFileProject;
use ryo_language::project::interface::ProjectServicePort;
use ryo_language::project::types::FlowRoles;
use ryo_language::project::types::TextRoles;
use ryo_language::walk::concepts::bound_walk::interface::BoundWalkServicePort as _;
use ryo_language::walk::concepts::numbered::interface::NumberedServicePort;
use ryo_language::walk::concepts::policy::interface::PolicyServicePort;
use ryo_language::walk::concepts::registrar::interface::RegistrarServicePort;
use ryo_language::walk::concepts::syntax_stream::interface::SyntaxStreamServicePort;
use ryo_language::walk::concepts::syntax_tree_provider::interface::SyntaxTreeProviderServicePort;
use ryo_language::walk::concepts::walk_factory::interface::WalkFactoryServicePort;
use ryo_language::walk::concepts::walk_provider::interface::WalkProviderServicePort;

/// Bind the selected inputs once and construct a walk for each reader.
pub(crate) fn build_walk<
    I,
    D,
    Words,
    Lookup,
    Cells,
    Text,
    Keys,
    Flow,
    Decoder,
    Diagnostics,
    Vocabulary,
    Terms,
>(
    instruments: I,
    dependencies: D,
) -> impl WalkFactoryServicePort<
    Worker: WalkProviderServicePort<Instruments = I>
                + EmbeddedReadersServicePort
                + SyntaxStreamServicePort
                + SyntaxTreeProviderServicePort
                + PolicyServicePort,
>
where
    I: Instruments,
    D: Fn(
            I,
        ) -> TextRoles<
            Words,
            Lookup,
            Cells,
            Text,
            Diagnostics,
            FlowRoles<Keys, Flow, Decoder, Vocabulary, Terms>,
        > + Send
        + Sync
        + 'static,
    Words: Dictionaries<Instruments = I>,
    Lookup: TreeLookup,
    Cells: CellsPort + Clone + Send + Sync + 'static,
    Text: Trees + Send + Sync + 'static,
    Terms: TermsServicePort + Clone + Send + Sync + 'static,
    Vocabulary: FlowServicePort + Clone + Send + Sync + 'static,
    Keys: KeysPort + Clone + Send + Sync + 'static,
    Decoder: Decoded + Clone + Send + Sync + 'static,
    Flow: Trees + Send + Sync + 'static,
    Diagnostics: DiagnosticRows + Clone + Send + Sync + 'static,
{
    let selected = ryo_language::walk::concepts::bound_walk::factory::new(
        instruments.clone(),
        dependencies,
        (
            crate::outbound::syntax::adapters::oxc_parser::factory::new,
            crate::outbound::syntax_tree::adapters::oxc_tree::factory::new,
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
            crate::domain::buffers::factory::new,
            build_readers,
        ),
    );
    move || crate::inbound::use_cases::walk::factory::new(instruments.clone(), selected.parts())
}

/// Bind the readers shared by every file visited on this worker.
pub(crate) fn build_readers<I, Words, V, S, M, K, Vocabulary, Terms>(
    instruments: &I,
    dictionaries: Words,
    views: V,
    syntax: S,
    model: M,
    keys: K,
    ReaderVocabulary {
        flow_words: vocabulary,
        terms,
    }: ReaderVocabulary<Vocabulary, Terms>,
) -> impl RelationReadersServicePort<I> + use<I, Words, V, S, M, K, Vocabulary, Terms>
where
    I: Instruments,
    Terms: TermsServicePort + Clone + Send + Sync + 'static,
    Vocabulary: FlowServicePort + Clone + Send + Sync + 'static,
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
    let names =
        crate::domain::name_facts::factory::new(kit(), view(), tree(), assembly.clone(), terms);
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
        keys.clone(),
        ryo_language::author::concepts::key_classes::factory::new(kit(), keys),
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
        flow_edge: rows::flow_edge::factory::new(kit(), tree(), vocabulary.clone()),
        flow_member: rows::flow_member::factory::new(kit(), view()),
        flow_step: rows::flow_step::factory::new(kit(), view(), syntax, vocabulary),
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
) -> impl ProviderServicePort<Derived = Linked, PerFile = NoPerFileProject>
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
) -> impl ProviderServicePort<Derived = Linked, PerFile = NoPerFileProject>
where
    I: Instruments,
    F: FilesServicePort + Send + Sync + 'static,
    C: ProjectContextServicePort + Send + Sync + 'static,
{
    let requirements =
        crate::domain::requirements::factory::new(instruments.clone(), packages.clone());
    let catalogs = crate::domain::catalogs::factory::new(
        instruments.clone(),
        packages.clone(),
        requirements.clone(),
    );
    let specifiers = crate::domain::specifiers::factory::new(instruments.clone());
    let links =
        crate::domain::links::factory::new(instruments.clone(), specifiers, packages.clone());
    project::factory::new(
        instruments.clone(),
        ProjectPorts {
            files: dependencies.files,
            manifests,
            packages: packages.clone(),
            catalogs: catalogs.clone(),
            links,
            context: dependencies.context,
            npm: npm::factory::new(
                instruments.clone(),
                packages.clone(),
                catalogs.clone(),
                requirements,
            ),
            pnpm: pnpm::factory::new(instruments.clone(), packages.clone(), catalogs.clone()),
            bun: bun::factory::new(instruments.clone(), catalogs),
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
    Text,
    Keys,
    Flow,
    Decoder,
    Vocabulary,
    Terms,
    Diagnostics,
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
        impl NumberedServicePort<
            Worker: SyntaxStreamServicePort + SyntaxTreeProviderServicePort + PolicyServicePort,
        >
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
            Text,
            Keys,
            Flow,
            Decoder,
            Vocabulary,
            Terms,
            Diagnostics,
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
            Text,
            Keys,
            Flow,
            Decoder,
            Vocabulary,
            Terms,
            Diagnostics,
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
            Text,
            Diagnostics,
            FlowRoles<Keys, Flow, Decoder, Vocabulary, Terms>,
        > + Send
        + Sync
        + 'static,
    Words: Dictionaries<Instruments = I>,
    Lookup: TreeLookup,
    Cells: CellsPort + Clone + Send + Sync + 'static,
    Text: Trees + Send + Sync + 'static,
    Terms: TermsServicePort + Clone + Send + Sync + 'static,
    Vocabulary: FlowServicePort + Clone + Send + Sync + 'static,
    Keys: KeysPort + Clone + Send + Sync + 'static,
    Decoder: Decoded + Clone + Send + Sync + 'static,
    Flow: Trees + Send + Sync + 'static,
    Diagnostics: DiagnosticRows + Clone + Send + Sync + 'static,
    R: RegistrarServicePort,
{
    let project_inputs = dependencies.project();
    let selection = ProjectServicePort::into_worker(dependencies);
    let instruments = selection.instruments;
    let walk = build_walk(instruments.clone(), selection.worker);
    let project = build_project(instruments.clone(), project_inputs);
    ryo_language::link!(
        NAME,
        walk: walk,
        project: project,
        manifests: crate::types::TypeScriptManifests,
        dictionaries: dictionaries,
        cells: cells,
        catalog: catalog,
        description: description,
        instruments: instruments,
        register: registrar,
    )
}
