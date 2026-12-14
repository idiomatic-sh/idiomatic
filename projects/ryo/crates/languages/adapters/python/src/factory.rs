//! Link or register this provider with caller-supplied dependencies.

use crate::domain::format_syntax::interface::FormatSyntaxServicePort;
use crate::domain::lexical_facts::interface::LexicalFactsServicePort;
use crate::domain::literal_expression_parsing::interface::LiteralExpressionParsingServicePort;
use crate::domain::literal_facts::service::LiteralWriter;
use crate::domain::model_declarations::interface::ModelDeclarations;
use crate::domain::model_declarations::service::ModelDeclarationsService;
use crate::domain::model_declarations::types::DeclarationsBuilder;
use crate::domain::model_definitions::interface::ModelDefinitions;
use crate::domain::model_definitions::service::ModelDefinitionsService;
use crate::domain::model_definitions::types::DefinitionsBuilder;
use crate::domain::model_flow::service::ModelFlowService;
use crate::domain::model_frames::service::ModelFramesService;
use crate::domain::model_lexical::interface::ModelLexical;
use crate::domain::model_lexical::service::ModelLexicalService;
use crate::domain::model_lexical::types::LexicalBuilder;
use crate::domain::model_names::service::ModelNamesService;
use crate::domain::model_reaching::service::ModelReachingService;
use crate::domain::model_resolution::interface::ModelResolution;
use crate::domain::model_resolution::service::ModelResolutionService;
use crate::domain::model_resolution::types::ResolutionBuilder;
use crate::domain::model_schedule::service::ModelScheduleService;
use crate::domain::model_view::types::ModelBuilder;
use crate::domain::name_facts::service::CallArgumentWriter;
use crate::domain::numeric_literals::service::NumericLiteralWriter;
use crate::domain::raw_format::interface::RawFormatServicePort;
use crate::domain::relations::collections::relations;
use crate::domain::standard_library::service::StandardImportWriter;

use std::sync::Arc;

use crate::types::{PythonSemantics, SemanticProvider};

use crate::domain::links::{interface::Links as _, service::LinksService};
use crate::domain::packages::types::MetadataDemand;
use crate::inbound::use_cases::project::factory as project_factory;
use crate::inbound::use_cases::project::service::{ProjectPorts, ReaderFactory};
use crate::inbound::use_cases::walk::readers::fills;
use crate::inbound::use_cases::walk::use_case::WalkNotes;
use crate::inbound::use_cases::walk::use_case::WalkPorts;
use crate::outbound::brace_format::factory::ruff_literal_braceformat;
use crate::outbound::format_syntax::factory::ruff_literal_cformat;
use crate::outbound::literal_expression::factory::ruff_string_annotation;
use crate::outbound::manifest_reading::factory::{pep621, pip, pipenv, poetry, uv};
use crate::outbound::manifest_reading::interface::ManifestReadingPort as _;
use crate::outbound::manifest_reading::types::{AvailableManifests, Claim, ManifestRead};
use crate::outbound::module_context::factory::filesystem;
use crate::outbound::notes::factory::postcard;
use fills::interface::{FillsServicePort, Readers, RelationReadersServicePort};
use ryo_language::project::interface::ProjectUseCase;
use ryo_language::{Instruments, ManifestFile, ManifestName};

use crate::domain::language::constants::PYTHON_MANIFESTS;

/// Factory building the five Python manifest readers for each project request.
#[derive(Clone, Copy, Debug, Default)]
struct PythonReaderFactory<I> {
    /// Measuring kit supplied by the linked provider.
    instruments: I,
}

impl<I: Instruments> ReaderFactory for PythonReaderFactory<I> {
    fn manifests(&self) -> &'static [ManifestName] {
        PYTHON_MANIFESTS
    }

    fn read_all(
        &self,
        available: &[ManifestFile],
        demand_of: &mut impl FnMut(&ManifestFile) -> Option<MetadataDemand>,
        on_reading: &mut impl FnMut(&ManifestFile, ManifestRead),
    ) {
        let pep621_reader = pep621(self.instruments.clone());
        let uv_reader = uv(self.instruments.clone());
        let poetry_reader = poetry(self.instruments.clone());
        let pip_reader = pip(
            self.instruments.clone(),
            AvailableManifests(available.to_vec()),
        );
        let pipenv_reader = pipenv(self.instruments.clone());
        for manifest in available {
            let Some(demand) = demand_of(manifest) else {
                continue;
            };
            if pep621_reader.claims(&manifest.path) == Claim::Reads {
                on_reading(manifest, pep621_reader.read(manifest, demand));
            }
            if uv_reader.claims(&manifest.path) == Claim::Reads {
                on_reading(manifest, uv_reader.read(manifest, demand));
            }
            if poetry_reader.claims(&manifest.path) == Claim::Reads {
                on_reading(manifest, poetry_reader.read(manifest, demand));
            }
            if pip_reader.claims(&manifest.path) == Claim::Reads {
                on_reading(manifest, pip_reader.read(manifest, demand));
            }
            if pipenv_reader.claims(&manifest.path) == Claim::Reads {
                on_reading(manifest, pipenv_reader.read(manifest, demand));
            }
        }
    }
}

/// Compose field projections shared by the module and embedded annotation walkers.
pub(crate) fn node_fields<I>(
    instruments: I,
) -> impl crate::domain::node_fields::interface::NodeFields + Send + Sync
where
    I: Instruments,
{
    crate::domain::node_fields::service::NodeFieldsService::new(
        instruments.clone(),
        crate::domain::expression_fields::service::ExpressionFieldsService::new(instruments),
    )
}

/// Bind the selected inputs once and construct a walk for each reader.
fn build_walk<I, L>(
    instruments: I,
    language: impl Fn(I) -> L + Send + Sync + 'static,
    nodes: impl Fn() -> <PythonSemantics as SemanticProvider<I>>::Nodes + Send + Sync + 'static,
    settings: crate::settings::Settings,
) -> impl ryo_language::WalkFactoryServicePort<
    Worker: ryo_language::walk::interface::WalkProviderServicePort<Instruments = I>,
>
where
    I: Instruments,
    L: ryo_language::walk::interface::LanguageServicePort + Send + Sync + 'static,
{
    move || {
        crate::inbound::use_cases::walk::factory::new(worker_ports(
            instruments.clone(),
            language(instruments.clone()),
            nodes(),
            settings,
        ))
    }
}

/// Select the same wire format for lexical facts and named columns.
const fn cells() -> impl ryo_language::Cells + Send + Sync + 'static {
    ryo_language::CellsService
}

/// Assemble relation readers for an indexed file.
pub(crate) fn direct_walk<I>(
    instruments: I,
    nodes: <PythonSemantics as SemanticProvider<I>>::Nodes,
    lexical: Arc<impl LexicalFactsServicePort + Send + Sync + 'static>,
) -> crate::types::PythonWalk<
    I,
    impl FillsServicePort<I>,
    impl crate::domain::indent_region::interface::IndentRegionServicePort + Send + Sync + 'static,
>
where
    I: Instruments,
{
    let literals = LiteralWriter::new(nodes, instruments.clone());
    let readers = relation_readers(instruments.clone(), nodes, literals.clone(), lexical);
    crate::types::PythonWalk {
        nodes,
        indentation: crate::domain::indent_region::factory::new(
            nodes,
            crate::domain::layout_facts::factory::new(
                nodes,
                crate::domain::token_links::factory::new(instruments.clone()),
                instruments.clone(),
            ),
            cells(),
            instruments.clone(),
        ),
        fills: fills::factory::new(instruments.clone(), readers),
        literals,
        instruments,
    }
}

/// Select lexical projections for both the relation readers and typing forms.
pub(crate) fn lexical_facts(
    nodes: impl crate::domain::node::interface::NodeServicePort + Clone + Send + Sync + 'static,
    instruments: impl Instruments,
) -> Arc<impl LexicalFactsServicePort + Send + Sync + 'static> {
    Arc::new(crate::domain::lexical_facts::factory::new(
        ModelLexicalService,
        ModelNamesService,
        nodes,
        cells(),
        ModelResolutionService,
        crate::domain::lexical_facts::interface::LexicalVocabulary {
            batch: crate::domain::model_names::factory::new(ModelNamesService, instruments.clone()),
            origins: crate::domain::unresolved_names::factory::new(
                crate::domain::unresolved_names::service::UnresolvedNamesService,
                instruments.clone(),
            ),
            builtins: crate::domain::qualification::factory::new(
                crate::domain::qualification::service::QualificationService,
                instruments.clone(),
            ),
        },
        instruments,
    ))
}

/// Share the same lexical and binding choices between whole-file and keyed reads.
pub(crate) fn semantic_rows(
    nodes: impl crate::domain::node::interface::NodeServicePort + Copy + Send + Sync + 'static,
    lexical: Arc<impl LexicalFactsServicePort + Send + Sync + 'static>,
    names: impl crate::domain::model_names::interface::FindName + Clone + Send + Sync + 'static,
    instruments: impl Instruments,
) -> (
    Arc<
        impl crate::domain::binding_facts::interface::BindingFactsServicePort + Send + Sync + 'static,
    >,
    Arc<impl crate::domain::keyed_rows::interface::KeyedRowsServicePort + Send + Sync + 'static>,
) {
    let lookup = Arc::new(crate::domain::lookup_path::factory::new(
        ModelLexicalService,
        ModelNamesService,
        Arc::clone(&lexical),
        ModelDeclarationsService,
        ModelDefinitionsService,
        instruments.clone(),
    ));
    let bindings = Arc::new(crate::domain::binding_facts::factory::new(
        ModelLexicalService,
        ModelNamesService,
        Arc::clone(&lexical),
        Arc::clone(&lookup),
        instruments.clone(),
    ));
    let keyed = Arc::new(crate::domain::keyed_rows::factory::new(
        nodes,
        lexical,
        Arc::clone(&bindings),
        lookup,
        names,
        crate::domain::model_view::service::ModelViewService,
        instruments,
    ));
    (bindings, keyed)
}

/// Bind every catalog reader once to the worker's instruments and projections.
pub(crate) fn relation_readers<I>(
    kit: I,
    nodes: <PythonSemantics as SemanticProvider<I>>::Nodes,
    literals: <PythonSemantics as SemanticProvider<I>>::Literals,
    lexical: Arc<impl LexicalFactsServicePort + Send + Sync + 'static>,
) -> impl RelationReadersServicePort<I>
where
    I: Instruments,
{
    let (bindings, keyed) =
        semantic_rows(nodes, Arc::clone(&lexical), ModelNamesService, kit.clone());
    let links = crate::domain::token_links::factory::new(kit.clone());
    let layout = || crate::domain::layout_facts::factory::new(nodes, links.clone(), kit.clone());
    let children = || crate::domain::node_categories::factory::new(kit.clone());
    let arguments = || CallArgumentWriter::new(nodes, kit.clone());
    let evaluation = crate::domain::annotation_evaluation::factory::new(nodes, kit.clone());
    let syntax = crate::domain::semantic_syntax::factory::new(nodes, kit.clone());
    let shapes = crate::domain::expression_shapes::factory::new(nodes, kit.clone());
    let types = crate::domain::expression_types::factory::new(nodes, kit.clone());
    let numbers = crate::domain::constant_numbers::factory::new(kit.clone());
    let keys = crate::domain::key_facts::factory::new(nodes, numbers, kit.clone());
    Readers {
        binding_event: relations::binding_event::factory::new(kit.clone(), Arc::clone(&bindings)),
        binding_resolution: relations::binding_resolution::factory::new(
            kit.clone(),
            Arc::clone(&bindings),
        ),
        binding_use: relations::binding_use::factory::new(kit.clone(), Arc::clone(&bindings)),
        annotation_evaluation: relations::annotation_evaluation::factory::new(
            kit.clone(),
            evaluation,
        ),
        compiler_feature: relations::compiler_feature::factory::new(kit.clone()),
        defines: relations::defines::factory::new(kit.clone(), Arc::clone(&lexical)),
        embedded_expression: relations::embedded_expression::factory::new(kit.clone(), syntax),
        function_terminal: relations::function_terminal::factory::new(kit.clone()),
        implicit_symbol: relations::implicit_symbol::factory::new(
            kit.clone(),
            Arc::clone(&lexical),
        ),
        language_target: relations::language_target::factory::new(kit.clone()),
        qualified_name: relations::qualified_name::factory::new(kit.clone(), Arc::clone(&lexical)),
        source_location: relations::source_location::factory::new(kit.clone(), nodes, layout()),
        syntax_error: relations::syntax_error::factory::new(kit.clone()),
        binding_read: relations::binding_read::factory::new(
            kit.clone(),
            Arc::clone(&bindings),
            Arc::clone(&keyed),
        ),
        binding_shadow: relations::binding_shadow::factory::new(
            kit.clone(),
            Arc::clone(&bindings),
            Arc::clone(&keyed),
        ),
        constant_key: relations::constant_key::factory::new(kit.clone(), nodes, keys),
        expression_shape: relations::expression_shape::factory::new(kit.clone(), shapes),
        expression_type: relations::expression_type::factory::new(kit.clone(), types),
        function: relations::function::factory::new(kit.clone(), nodes),
        inherits: relations::inherits::factory::new(kit.clone(), nodes),
        lookup_scope: relations::lookup_scope::factory::new(
            kit.clone(),
            bindings,
            Arc::clone(&keyed),
        ),
        reference: relations::reference::factory::new(
            kit.clone(),
            Arc::clone(&lexical),
            Arc::clone(&keyed),
        ),
        resolves: relations::resolves::factory::new(
            kit.clone(),
            Arc::clone(&lexical),
            Arc::clone(&keyed),
        ),
        scope: relations::scope::factory::new(kit.clone(), lexical, keyed),
        token_link: relations::token_link::factory::new(
            kit.clone(),
            nodes,
            ModelNamesService,
            links.clone(),
            layout(),
        ),
        annotates: relations::annotates::factory::new(kit.clone(), nodes, children()),
        assigns: relations::assigns::factory::new(kit.clone(), nodes, children()),
        static_call: relations::static_call::factory::new(kit.clone(), nodes, children()),
        bytes_literal: relations::bytes_literal::factory::new(kit.clone(), literals.clone()),
        call_argument: relations::call_argument::factory::new(kit.clone(), arguments()),
        comment: relations::comment::factory::new(kit.clone(), nodes, layout()),
        decorates: relations::decorates::factory::new(kit.clone(), nodes, arguments()),
        identifier: relations::identifier::factory::new(kit.clone(), nodes),
        interpolated_string_literal: relations::interpolated_string_literal::factory::new(
            kit.clone(),
            literals.clone(),
        ),
        literal_properties: relations::literal_properties::factory::new(
            kit.clone(),
            literals.clone(),
        ),
        numeric_literal: relations::numeric_literal::factory::new(
            kit.clone(),
            NumericLiteralWriter::new(nodes, kit.clone()),
        ),
        parameter: relations::parameter::factory::new(kit.clone(), nodes, arguments()),
        standard_library_import: relations::standard_library_import::factory::new(
            kit.clone(),
            StandardImportWriter::new(nodes, kit.clone(), arguments()),
        ),
        static_import: relations::static_import::factory::new(kit.clone(), nodes, arguments()),
        string_literal: relations::string_literal::factory::new(kit, literals),
    }
}

/// Build the standard format writer using the linked provider's node selection.
fn fstrings<I>(
    nodes: <PythonSemantics as SemanticProvider<I>>::Nodes,
    instruments: I,
) -> <PythonSemantics as SemanticProvider<I>>::FStrings
where
    I: Instruments,
{
    crate::domain::standard_format_spec::service::FStringWriter::new(
        nodes,
        crate::domain::spec_facts::service::SpecFactsService::new(nodes, instruments.clone()),
        instruments,
    )
}

/// Bind the syntax worker and its semantic passes for both entry points.
pub(crate) fn worker_ports<I, A, G>(
    instruments: I,
    language: A,
    nodes: G,
    settings: crate::settings::Settings,
) -> WalkPorts<
    impl crate::outbound::syntax::interface::SyntaxOutboundPort<I>,
    impl crate::outbound::notes::interface::NotesPort,
    I,
    impl crate::outbound::brace_format::interface::BraceFormatPort,
    impl crate::outbound::format_syntax::interface::FormatSyntaxPort,
    impl crate::outbound::literal_expression::interface::LiteralExpressionPort,
    A,
    impl crate::domain::fact_notes::interface::FactNotesServicePort,
    impl crate::domain::string_annotations::interface::StringAnnotationsServicePort
    + Send
    + Sync
    + 'static,
    impl FillsServicePort<I>,
    impl FormatSyntaxServicePort<Nodes = G> + Send + Sync + 'static,
    impl RawFormatServicePort<Nodes = G> + Send + Sync + 'static,
    impl LiteralExpressionParsingServicePort<Nodes = G> + Send + Sync + 'static,
    impl crate::domain::indent_region::interface::IndentRegionServicePort + Send + Sync + 'static,
>
where
    I: Instruments,
    G: crate::domain::node::interface::NodeServicePort + Copy + Send + Sync + 'static,
    PythonSemantics: SemanticProvider<I, Nodes = G>,
    <PythonSemantics as SemanticProvider<I>>::Builder: Clone + Send + Sync + 'static,
    A: ryo_language::walk::interface::LanguageServicePort + Send + Sync + 'static,
{
    let builder = model_builder(instruments.clone());
    let lexical = lexical_facts(nodes, instruments.clone());
    WalkPorts {
        formats: crate::domain::format_syntax::factory::new(nodes, instruments.clone()),
        raw_fields: crate::domain::raw_format::factory::new(nodes, instruments.clone()),
        literal_parses: crate::domain::literal_expression_parsing::factory::new(
            nodes,
            instruments.clone(),
        ),
        fstrings: fstrings(nodes, instruments.clone()),
        direct: direct_walk(instruments.clone(), nodes, Arc::clone(&lexical)),
        terminals: crate::domain::terminal_facts::service::TerminalFactsService::new(
            nodes,
            instruments.clone(),
        ),
        shapes: crate::domain::shape_facts::service::ShapeFactsService::new(
            nodes,
            instruments.clone(),
        ),
        renderer: crate::domain::rendering::service::RenderingService::new(instruments.clone()),
        types: crate::domain::type_facts::service::TypeFactsService::new(
            nodes,
            instruments.clone(),
        ),
        annotations: crate::domain::string_annotations::factory::new(
            builder.clone(),
            ModelLexicalService,
            lexical,
            crate::domain::semantic_syntax::factory::new(nodes, instruments.clone()),
            instruments.clone(),
        ),
        builder,
        language,
        settings,
        syntax: crate::outbound::syntax::adapters::ruff_python_parser::factory::new(
            settings,
            instruments.clone(),
            node_fields(instruments.clone()),
            nodes,
        ),
        notes: WalkNotes {
            facts: crate::domain::fact_notes::factory::new(nodes, instruments.clone()),
            codec: postcard(instruments.clone()),
        },
        instruments: instruments.clone(),
        brace_format: ruff_literal_braceformat(instruments.clone()),
        format_syntax: ruff_literal_cformat(instruments.clone()),
        literal_expression: ruff_string_annotation(instruments),
    }
}

/// Bind project discovery, manifest readers and note decoding for both entry points.
pub(crate) fn build_project<I, F, C>(
    instruments: I,
    dependencies: ryo_language::ProjectDependencies<F, C>,
) -> impl ProjectUseCase<Derived = crate::domain::links::types::Linked>
+ ryo_language::project::interface::PerFileProject
where
    I: Instruments,
    F: ryo_language::FilesServicePort + Send + Sync + 'static,
    C: ryo_language::ProjectContextServicePort + Send + Sync + 'static,
{
    project_factory::new(ProjectPorts {
        manifests: crate::domain::manifests::service::ManifestsService::new(instruments.clone()),
        links: LinksService.resolver(instruments.clone()),
        namespace: crate::domain::project_namespace::service::ProjectNamespaceService::new(
            instruments.clone(),
        ),
        merging: crate::domain::merging::service::MergingService::new(instruments.clone()),
        files: dependencies.files,
        project_context: dependencies.context,
        readers: PythonReaderFactory {
            instruments: instruments.clone(),
        },
        module_context: filesystem(instruments.clone()),
        notes: postcard(instruments.clone()),
        instruments,
    })
}

impl<I: Instruments> SemanticProvider<I> for PythonSemantics {
    type FStrings = crate::domain::standard_format_spec::service::FStringWriter<
        I,
        Self::Nodes,
        crate::domain::spec_facts::service::SpecFactsService<I, Self::Nodes>,
    >;
    type Literals = LiteralWriter<I, Self::Nodes>;
    type Nodes = crate::domain::node::service::NodeService;
    type Builder = ModelBuilder<
        I,
        <ModelLexicalService as ModelLexical>::Builder<I, ModelLexicalService, ModelNamesService>,
        <ModelDeclarationsService as ModelDeclarations>::Builder<
            I,
            ModelLexicalService,
            ModelDeclarationsService,
        >,
        <ModelDefinitionsService as ModelDefinitions>::Builder<
            I,
            ModelLexicalService,
            ModelDeclarationsService,
            ModelNamesService,
        >,
        <ModelResolutionService as ModelResolution>::Builder<
            I,
            ModelLexicalService,
            ModelResolutionService,
        >,
        ModelScheduleService<I, ModelLexicalService, ModelDefinitionsService>,
        ModelFlowService<
            I,
            ModelLexicalService,
            ModelDefinitionsService,
            ModelDeclarationsService,
            ModelFramesService<I>,
            ModelReachingService<
                I,
                ModelLexicalService,
                ModelDefinitionsService,
                ModelDeclarationsService,
                ModelFramesService<I>,
                ModelNamesService,
            >,
        >,
        ModelNamesService,
        ModelDefinitionsService,
    >;
}

/// Bind all semantic stages once when linking a Python provider.
pub(crate) fn model_builder<I>(instruments: I) -> <PythonSemantics as SemanticProvider<I>>::Builder
where
    I: Instruments,
{
    let resolution = ModelResolutionService;
    let lexical = ModelLexicalService;
    let declarations = ModelDeclarationsService;
    let definitions = ModelDefinitionsService;
    let names = ModelNamesService;
    let frames = ModelFramesService::new(instruments.clone());
    let lexical_pass = LexicalBuilder {
        lexical,
        names,
        instruments: instruments.clone(),
    };
    let declarations_pass = DeclarationsBuilder {
        lexical,
        declarations,
        instruments: instruments.clone(),
    };
    let definitions_pass = DefinitionsBuilder {
        lexical,
        declarations,
        names,
        instruments: instruments.clone(),
    };
    let resolution_pass = ResolutionBuilder {
        lexical,
        resolution,
        instruments: instruments.clone(),
    };
    ModelBuilder {
        lexical: lexical_pass,
        declarations: declarations_pass,
        definitions: definitions_pass,
        resolution: resolution_pass,
        schedule: ModelScheduleService::new(lexical, definitions, instruments.clone()),
        flow: ModelFlowService::new(
            lexical,
            definitions,
            declarations,
            frames.clone(),
            ModelReachingService::new(
                lexical,
                definitions,
                declarations,
                frames,
                names,
                instruments.clone(),
            ),
            instruments.clone(),
        ),
        names,
        routing: definitions,
        instruments,
    }
}

/// Registers Python's concrete walk and project reader with `registrar`.
///
/// # Errors
///
/// Returns `FixedNamesError` if Python's fixed vocabulary contains an empty or duplicate entry.
pub fn new<I, F, C, R>(
    instruments: I,
    dependencies: ryo_language::ProjectDependencies<F, C>,
    dictionaries: impl ryo_language::Dictionaries<Instruments = I>,
    registrar: &mut R,
    settings: crate::settings::Settings,
) -> Result<R::Registered, ryo_language::FixedNamesError>
where
    I: Instruments,
    F: ryo_language::FilesServicePort + Send + Sync + 'static,
    C: ryo_language::ProjectContextServicePort + Send + Sync + 'static,
    R: ryo_language::LanguageRegistration<I>,
{
    let walk = build_walk(
        instruments.clone(),
        crate::domain::language::factory::new,
        crate::domain::node::factory::new,
        settings,
    );
    let project = build_project(instruments.clone(), dependencies);
    ryo_language::link!(
        crate::domain::language::constants::NAME,
        walk: walk,
        project: project,
        manifests: crate::types::PythonManifests,
        dictionaries: dictionaries,
        instruments: instruments,
        register: registrar,
    )
}
