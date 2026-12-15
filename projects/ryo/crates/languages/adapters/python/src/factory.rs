//! Link or register this provider with caller-supplied dependencies.

use crate::domain::format_syntax::interface::FormatSyntaxServicePort;
use crate::domain::lexical_facts::interface::LexicalFactsServicePort;
use crate::domain::literal_expression_parsing::interface::LiteralExpressionParsingServicePort;
use crate::domain::literal_facts::service::LiteralWriter;
use crate::domain::model_declarations::interface::ModelDeclarationsServicePort;
use crate::domain::model_declarations::service::ModelDeclarationsService;
use crate::domain::model_declarations::types::DeclarationsBuilder;
use crate::domain::model_definitions::interface::ModelDefinitionsServicePort;
use crate::domain::model_definitions::service::ModelDefinitionsService;
use crate::domain::model_definitions::types::DefinitionsBuilder;
use crate::domain::model_flow::service::ModelFlowService;
use crate::domain::model_frames::service::ModelFramesService;
use crate::domain::model_lexical::interface::ModelLexical;
use crate::domain::model_lexical::service::ModelLexicalService;
use crate::domain::model_lexical::types::LexicalBuilder;
use crate::domain::model_names::service::ModelNamesService;
use crate::domain::model_reaching::service::ModelReachingService;
use crate::domain::model_resolution::interface::ModelResolutionServicePort;
use crate::domain::model_resolution::service::ModelResolutionService;
use crate::domain::model_resolution::types::ResolutionBuilder;
use crate::domain::model_schedule::service::ModelScheduleService;
use crate::domain::model_view::types::ModelBuilder;
use crate::domain::module_context::interface::ModuleContextServicePort as _;
use crate::domain::name_facts::service::CallArgumentWriter;
use crate::domain::numeric_literals::service::NumericLiteralWriter;
use crate::domain::raw_format::interface::RawFormatServicePort;
use crate::domain::relations::collections::relations;
use crate::domain::standard_library::service::StandardImportWriter;
use crate::domain::unresolved_names::interface::UnresolvedNames;
use crate::domain::unresolved_names::service::UnresolvedNamesService;
use crate::domain::unresolved_names::types::Unresolved;

use std::sync::Arc;

use crate::types::{PythonSemantics, SemanticProvider};

use crate::domain::packages::types::MetadataDemand;
use crate::inbound::use_cases::project::factory as project_factory;
use crate::inbound::use_cases::project::service::{ProjectPorts, ReaderFactory};
use crate::inbound::use_cases::walk::readers::fills;
use crate::inbound::use_cases::walk::use_case::WalkNotes;
use crate::inbound::use_cases::walk::use_case::WalkPorts;
use crate::outbound::brace_format::adapters::ruff_literal_braceformat;
use crate::outbound::format_syntax::adapters::ruff_literal_cformat;
use crate::outbound::literal_expression::adapters::ruff_string_annotation;
use crate::outbound::manifest_reading::adapters::{pep621, pip, pipenv, poetry, uv};
use crate::outbound::manifest_reading::interface::{ManifestReadingOutboundPort, RequirementPorts};
use crate::outbound::manifest_reading::types::{AvailableManifests, Claim, ManifestRead};
use crate::outbound::module_context::adapters::filesystem;
use fills::interface::{FillsServicePort, Readers, RelationReadersServicePort};
use relations::annotation_evaluation;
use ryo_language::project::interface::ProjectUseCase;
use ryo_language::{Instruments, ManifestFile, ManifestName};

use crate::domain::language::constants::PYTHON_MANIFESTS;

/// Only pip needs the current inventory to follow includes.
struct PythonReaderFactory<E, U, T, F, V> {
    /// Standard project metadata.
    pep621: E,
    /// Workspace membership and package redirects.
    uv: U,
    /// Poetry tables.
    poetry: T,
    /// Requirement files bound to the current inventory.
    pip: F,
    /// Pipfile declarations.
    pipenv: V,
}

impl<E, U, T, F, R, V> ReaderFactory for PythonReaderFactory<E, U, T, F, V>
where
    E: ManifestReadingOutboundPort,
    U: ManifestReadingOutboundPort,
    T: ManifestReadingOutboundPort,
    F: Fn(AvailableManifests) -> R + Send + Sync,
    R: ManifestReadingOutboundPort,
    V: ManifestReadingOutboundPort,
{
    fn manifests(&self) -> &'static [ManifestName] {
        PYTHON_MANIFESTS
    }

    fn read_all(
        &self,
        available: &[ManifestFile],
        demand_of: &mut impl FnMut(&ManifestFile) -> Option<MetadataDemand>,
        on_reading: &mut impl FnMut(&ManifestFile, ManifestRead),
    ) {
        let pip_reader = (self.pip)(AvailableManifests(available.to_vec()));
        for manifest in available {
            let Some(demand) = demand_of(manifest) else {
                continue;
            };
            if self.pep621.claims(&manifest.path) == Claim::Reads {
                on_reading(manifest, self.pep621.read(manifest, demand));
            }
            if self.uv.claims(&manifest.path) == Claim::Reads {
                on_reading(manifest, self.uv.read(manifest, demand));
            }
            if self.poetry.claims(&manifest.path) == Claim::Reads {
                on_reading(manifest, self.poetry.read(manifest, demand));
            }
            if pip_reader.claims(&manifest.path) == Claim::Reads {
                on_reading(manifest, pip_reader.read(manifest, demand));
            }
            if self.pipenv.claims(&manifest.path) == Claim::Reads {
                on_reading(manifest, self.pipenv.read(manifest, demand));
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
    dictionaries: impl ryo_language::Dictionaries<Instruments = I>,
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
            crate::domain::model_names::factory::new(
                ModelNamesService,
                dictionaries.clone(),
                instruments.clone(),
            ),
            ryo_language::DiagnosticRowsService::new(instruments.clone(), dictionaries.clone()),
            model_lookups(ModelLexicalService, instruments.clone()),
            language(instruments.clone()),
            nodes(),
            settings,
        ))
    }
}

/// Select one vocabulary for the walk's qualified origins and the project's unnamed requirements.
const fn unresolved_names() -> impl UnresolvedNames + Send + Sync + 'static {
    UnresolvedNamesService
}

/// Select the same wire format for lexical facts and named columns.
const fn cells() -> impl ryo_language::Cells + Send + Sync + 'static {
    ryo_language::CellsService
}

/// Assemble relation readers for an indexed file.
pub(crate) fn direct_walk<
    I,
    L,
    S,
    Voc: crate::domain::model_names::interface::NameBatchServicePort,
    Diag: ryo_language::DiagnosticRows + Send + Sync + 'static,
>(
    spelling: Voc,
    diagnostics: Diag,
    model: &ModelLookups<I, S>,
    nodes: <PythonSemantics as SemanticProvider<I>>::Nodes,
    lexical: Arc<L>,
) -> crate::types::PythonWalk<
    I,
    impl FillsServicePort<I> + use<Diag, Voc, I, L, S>,
    impl crate::domain::indent_region::interface::IndentRegionServicePort
    + Send
    + Sync
    + 'static
    + use<Diag, Voc, I, L, S>,
    Voc,
>
where
    I: Instruments,
    S: ModelLexical + Clone + Send + Sync + 'static,
    L: LexicalFactsServicePort + Send + Sync + 'static,
{
    let instruments = model.instruments.clone();
    let literals = LiteralWriter::new(spelling.clone(), nodes, instruments.clone());
    let readers = relation_readers(
        spelling.clone(),
        diagnostics,
        model,
        nodes,
        literals.clone(),
        lexical,
    );
    crate::types::PythonWalk {
        nodes,
        indentation: crate::domain::indent_region::factory::new(
            spelling.clone(),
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
pub(crate) fn lexical_facts<
    I,
    G,
    S,
    Voc: crate::domain::model_names::interface::NameBatchServicePort,
>(
    spelling: Voc,
    nodes: G,
    model: &ModelLookups<I, S>,
) -> Arc<impl LexicalFactsServicePort + Send + Sync + 'static + use<Voc, I, G, S>>
where
    I: Instruments,
    S: ModelLexical + Clone + Send + Sync + 'static,
    G: crate::domain::node::interface::NodeServicePort + Clone + Send + Sync + 'static,
{
    let instruments = model.instruments.clone();
    Arc::new(crate::domain::lexical_facts::factory::new(
        model.lexical.clone(),
        model.names,
        nodes,
        cells(),
        model.resolution.clone(),
        crate::domain::lexical_facts::interface::LexicalVocabulary {
            batch: spelling,
            origins: crate::domain::unresolved_names::factory::new(
                unresolved_names(),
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
pub(crate) fn semantic_rows<
    I,
    G,
    L,
    N,
    S,
    Voc: crate::domain::model_names::interface::NameBatchServicePort,
>(
    spelling: Voc,
    nodes: G,
    lexical: Arc<L>,
    names: N,
    model: &ModelLookups<I, S>,
) -> (
    Arc<
        impl crate::domain::binding_facts::interface::BindingFactsServicePort
        + Send
        + Sync
        + 'static
        + use<Voc, I, G, L, N, S>,
    >,
    Arc<
        impl crate::domain::keyed_rows::interface::KeyedRowsServicePort
        + Send
        + Sync
        + 'static
        + use<Voc, I, G, L, N, S>,
    >,
)
where
    I: Instruments,
    S: ModelLexical + Clone + Send + Sync + 'static,
    G: crate::domain::node::interface::NodeServicePort + Copy + Send + Sync + 'static,
    L: LexicalFactsServicePort + Send + Sync + 'static,
    N: crate::domain::model_names::interface::FindName + Clone + Send + Sync + 'static,
{
    let instruments = model.instruments.clone();
    let lookup = Arc::new(crate::domain::lookup_path::factory::new(
        spelling.clone(),
        model.lexical.clone(),
        Arc::clone(&lexical),
        model.declarations.clone(),
        model.definitions.clone(),
        instruments.clone(),
    ));
    let bindings = Arc::new(crate::domain::binding_facts::factory::new(
        spelling.clone(),
        model.lexical.clone(),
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
pub(crate) fn relation_readers<
    I,
    L,
    S,
    Voc: crate::domain::model_names::interface::NameBatchServicePort,
    Diag: ryo_language::DiagnosticRows + Send + Sync + 'static,
>(
    spelling: Voc,
    diagnostics: Diag,
    model: &ModelLookups<I, S>,
    nodes: <PythonSemantics as SemanticProvider<I>>::Nodes,
    literals: <PythonSemantics as SemanticProvider<I>>::Literals<Voc>,
    lexical: Arc<L>,
) -> impl RelationReadersServicePort<I> + use<Diag, Voc, I, L, S>
where
    I: Instruments,
    S: ModelLexical + Clone + Send + Sync + 'static,
    L: LexicalFactsServicePort + Send + Sync + 'static,
{
    let kit = model.instruments.clone();
    let (bindings, keyed) = semantic_rows(
        spelling.clone(),
        nodes,
        Arc::clone(&lexical),
        model.names,
        model,
    );
    let links = crate::domain::token_links::factory::new(kit.clone());
    let layout = || crate::domain::layout_facts::factory::new(nodes, links.clone(), kit.clone());
    let children = || crate::domain::node_categories::factory::new(kit.clone());
    let arguments = || CallArgumentWriter::new(spelling.clone(), nodes, kit.clone());
    let evaluation = crate::domain::annotation_evaluation::factory::new(nodes, kit.clone());
    let syntax = crate::domain::semantic_syntax::factory::new(spelling.clone(), nodes, kit.clone());
    let shapes = crate::domain::expression_shapes::factory::new(nodes, kit.clone());
    let types = crate::domain::expression_types::factory::new(spelling.clone(), nodes, kit.clone());
    let numbers = crate::domain::constant_numbers::factory::new(kit.clone());
    let keys =
        crate::domain::key_facts::factory::new(spelling.clone(), nodes, numbers, kit.clone());
    Readers {
        binding_event: relations::binding_event::factory::new(kit.clone(), Arc::clone(&bindings)),
        binding_resolution: relations::binding_resolution::factory::new(
            kit.clone(),
            Arc::clone(&bindings),
        ),
        binding_use: relations::binding_use::factory::new(kit.clone(), Arc::clone(&bindings)),
        annotation_evaluation: annotation_evaluation::factory::new(
            spelling.clone(),
            kit.clone(),
            evaluation,
        ),
        compiler_feature: relations::compiler_feature::factory::new(spelling.clone(), kit.clone()),
        defines: relations::defines::factory::new(kit.clone(), Arc::clone(&lexical)),
        embedded_expression: relations::embedded_expression::factory::new(kit.clone(), syntax),
        function_terminal: relations::function_terminal::factory::new(
            crate::domain::terminal_facts::service::TerminalFactsService::new(
                spelling.clone(),
                nodes,
                kit.clone(),
            ),
            kit.clone(),
        ),
        implicit_symbol: relations::implicit_symbol::factory::new(
            kit.clone(),
            Arc::clone(&lexical),
        ),
        language_target: relations::language_target::factory::new(kit.clone()),
        qualified_name: relations::qualified_name::factory::new(kit.clone(), Arc::clone(&lexical)),
        source_location: relations::source_location::factory::new(kit.clone(), nodes, layout()),
        syntax_error: relations::syntax_error::factory::new(kit.clone(), diagnostics),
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
        expression_shape: relations::expression_shape::factory::new(
            crate::domain::shape_facts::service::ShapeFactsService::new(
                spelling.clone(),
                nodes,
                kit.clone(),
            ),
            kit.clone(),
            shapes,
        ),
        expression_type: relations::expression_type::factory::new(kit.clone(), types),
        function: relations::function::factory::new(spelling.clone(), kit.clone(), nodes),
        inherits: relations::inherits::factory::new(spelling.clone(), kit.clone(), nodes),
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
            spelling.clone(),
            kit.clone(),
            nodes,
            links.clone(),
            layout(),
        ),
        annotates: relations::annotates::factory::new(
            spelling.clone(),
            kit.clone(),
            nodes,
            children(),
        ),
        assigns: relations::assigns::factory::new(kit.clone(), nodes, children()),
        static_call: relations::static_call::factory::new(
            spelling.clone(),
            kit.clone(),
            nodes,
            children(),
        ),
        bytes_literal: relations::bytes_literal::factory::new(kit.clone(), literals.clone()),
        call_argument: relations::call_argument::factory::new(kit.clone(), arguments()),
        comment: relations::comment::factory::new(spelling.clone(), kit.clone(), nodes, layout()),
        decorates: relations::decorates::factory::new(
            spelling.clone(),
            kit.clone(),
            nodes,
            arguments(),
        ),
        identifier: relations::identifier::factory::new(
            kit.clone(),
            crate::domain::node::types::IdentifierWriter {
                nodes,
                instruments: kit.clone(),
                spelling: spelling.clone(),
            },
        ),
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
            NumericLiteralWriter::new(spelling.clone(), nodes, kit.clone()),
        ),
        parameter: relations::parameter::factory::new(
            spelling.clone(),
            kit.clone(),
            nodes,
            arguments(),
        ),
        standard_library_import: relations::standard_library_import::factory::new(
            kit.clone(),
            StandardImportWriter::new(spelling.clone(), nodes, kit.clone(), arguments()),
        ),
        static_import: relations::static_import::factory::new(
            spelling.clone(),
            kit.clone(),
            nodes,
            arguments(),
        ),
        string_literal: relations::string_literal::factory::new(kit, literals),
    }
}

/// Build the standard format writer using the linked provider's node selection.
fn fstrings<I, Voc: crate::domain::model_names::interface::NameBatchServicePort>(
    spelling: Voc,
    nodes: <PythonSemantics as SemanticProvider<I>>::Nodes,
    instruments: I,
) -> <PythonSemantics as SemanticProvider<I>>::FStrings<Voc>
where
    I: Instruments,
{
    crate::domain::standard_format_spec::service::FStringWriter::new(
        spelling.clone(),
        nodes,
        crate::domain::spec_facts::service::SpecFactsService::new(nodes, instruments.clone()),
        instruments,
    )
}

/// Bind the syntax worker and its semantic passes for both entry points.
pub(crate) fn worker_ports<
    I,
    A,
    G,
    S,
    Voc: crate::domain::model_names::interface::NameBatchServicePort,
>(
    spelling: Voc,
    diagnostics: impl ryo_language::DiagnosticRows + Send + Sync + 'static,
    model: ModelLookups<I, S>,
    language: A,
    nodes: G,
    settings: crate::settings::Settings,
) -> WalkPorts<
    impl crate::domain::model_view::interface::ParsedModuleServicePort<I>,
    impl crate::outbound::notes::interface::NotesOutboundPort,
    I,
    impl crate::outbound::brace_format::interface::BraceFormatOutboundPort,
    impl crate::outbound::format_syntax::interface::FormatSyntaxOutboundPort,
    impl crate::outbound::literal_expression::interface::LiteralExpressionOutboundPort,
    A,
    impl crate::domain::fact_notes::interface::FactNotesServicePort,
    impl FillsServicePort<I>,
    impl FormatSyntaxServicePort<Nodes = G> + Send + Sync + 'static,
    impl RawFormatServicePort<Nodes = G> + Send + Sync + 'static,
    impl LiteralExpressionParsingServicePort<Nodes = G> + Send + Sync + 'static,
    impl crate::domain::indent_region::interface::IndentRegionServicePort + Send + Sync + 'static,
    Voc,
>
where
    I: Instruments,
    G: crate::domain::node::interface::NodeServicePort + Copy + Send + Sync + 'static,
    S: ModelLexical<Builder<I, ModelNamesService> = LexicalBuilder<I, S, ModelNamesService>>
        + Clone
        + Send
        + Sync
        + 'static,
    PythonSemantics: SemanticProvider<I, Nodes = G, Builder = WorkerModel<I, S>>,
    A: ryo_language::walk::interface::LanguageServicePort + Send + Sync + 'static,
{
    let instruments = model.instruments.clone();
    let builder = model_builder(&model);
    let lexical = lexical_facts(spelling.clone(), nodes, &model);
    WalkPorts {
        spelling: spelling.clone(),
        formats: crate::domain::format_syntax::factory::new(
            spelling.clone(),
            nodes,
            instruments.clone(),
        ),
        raw_fields: crate::domain::raw_format::factory::new(
            spelling.clone(),
            nodes,
            instruments.clone(),
        ),
        literal_parses: crate::domain::literal_expression_parsing::factory::new(
            spelling.clone(),
            nodes,
            instruments.clone(),
        ),
        fstrings: fstrings(spelling.clone(), nodes, instruments.clone()),
        direct: direct_walk(
            spelling.clone(),
            diagnostics,
            &model,
            nodes,
            Arc::clone(&lexical),
        ),
        renderer: crate::domain::rendering::service::RenderingService::new(
            spelling.clone(),
            instruments.clone(),
        ),
        types: crate::domain::type_facts::service::TypeFactsService::new(
            nodes,
            instruments.clone(),
        ),
        language,
        settings,
        syntax: crate::outbound::syntax::adapters::ruff_python_parser::factory::new(
            settings,
            instruments.clone(),
            node_fields(instruments.clone()),
            nodes,
            crate::domain::string_annotations::factory::new(
                builder.clone(),
                model.lexical,
                lexical,
                crate::domain::semantic_syntax::factory::new(
                    spelling.clone(),
                    nodes,
                    instruments.clone(),
                ),
                instruments.clone(),
            ),
        ),
        builder,
        notes: WalkNotes {
            facts: crate::domain::fact_notes::factory::new(nodes, instruments.clone()),
            codec: crate::outbound::notes::adapters::postcard::factory::new(instruments.clone()),
        },
        instruments: instruments.clone(),
        brace_format: ruff_literal_braceformat::factory::new(
            crate::domain::brace_grammar::factory::new(instruments.clone()),
            instruments.clone(),
        ),
        format_syntax: ruff_literal_cformat::factory::new(
            crate::domain::percent_grammar::factory::new(instruments.clone()),
            instruments.clone(),
        ),
        literal_expression: ruff_string_annotation::factory::new(instruments),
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
    let patterns = crate::domain::patterns::factory::new(instruments.clone());
    let packages = crate::domain::packages::factory::new(patterns, instruments.clone());
    let requirements = crate::domain::dependencies::factory::new(
        packages.clone(),
        unresolved_names().unknown(Unresolved::UnnamedRequirement),
        instruments.clone(),
    );
    let reader_ports = RequirementPorts {
        packages: packages.clone(),
        dependencies: requirements.clone(),
    };
    let context = crate::domain::module_context::factory::new(instruments.clone());
    let inventory = context.inventory();
    let pip_instruments = instruments.clone();
    project_factory::new(ProjectPorts {
        packages: packages.clone(),
        dependencies: requirements,
        manifests: crate::domain::manifests::factory::new(instruments.clone()),
        links: crate::domain::links::factory::new(instruments.clone()),
        namespace: crate::domain::project_namespace::factory::new(instruments.clone()),
        merging: crate::domain::merging::factory::new(instruments.clone()),
        files: dependencies.files,
        project_context: dependencies.context,
        readers: PythonReaderFactory {
            pep621: pep621::factory::new(reader_ports.clone(), instruments.clone()),
            uv: uv::factory::new(packages, instruments.clone()),
            poetry: poetry::factory::new(reader_ports.clone(), instruments.clone()),
            pipenv: pipenv::factory::new(reader_ports.clone(), instruments.clone()),
            pip: move |available| {
                pip::factory::new(reader_ports.clone(), pip_instruments.clone(), available)
            },
        },
        module_context: filesystem::factory::new(context, inventory, instruments.clone()),
        notes: crate::outbound::notes::adapters::postcard::factory::new(instruments.clone()),
        instruments,
    })
}

/// Providers bound once for both the whole-file passes and the relation readers.
type Declarations<I, L> = ModelDeclarationsService<I, L>;
/// Indexed definitions with the same declaration rules.
type Definitions<I, L> = ModelDefinitionsService<I, L, Declarations<I, L>>;
/// Resolution over the worker's namespace and definition indexes.
type Resolution<I, L> =
    ModelResolutionService<I, L, Declarations<I, L>, Definitions<I, L>, ModelNamesService>;

/// The composition root's shared model readers.
pub(crate) struct ModelLookups<I, L> {
    /// Read syntax and scope positions.
    lexical: L,
    /// Intern and classify names.
    names: ModelNamesService,
    /// Redirect global and nonlocal bindings.
    pub(crate) declarations: Declarations<I, L>,
    /// Read and route indexed definitions.
    pub(crate) definitions: Definitions<I, L>,
    /// Resolve individual reads and the whole-file model.
    pub(crate) resolution: Resolution<I, L>,
    /// Recorder supplied by the worker.
    instruments: I,
}

/// Bind a single set of lookups for all consumers on the worker.
pub(crate) fn model_lookups<I, L>(lexical: L, instruments: I) -> ModelLookups<I, L>
where
    I: Instruments,
    L: ModelLexical + Clone,
{
    let names = ModelNamesService;
    let declarations =
        crate::domain::model_declarations::factory::new(lexical.clone(), instruments.clone());
    let definitions = crate::domain::model_definitions::factory::new(
        lexical.clone(),
        declarations.clone(),
        instruments.clone(),
    );
    let resolution = crate::domain::model_resolution::factory::new(
        lexical.clone(),
        declarations.clone(),
        definitions.clone(),
        names,
        instruments.clone(),
    );
    ModelLookups {
        lexical,
        names,
        declarations,
        definitions,
        resolution,
        instruments,
    }
}

impl<I: Instruments> SemanticProvider<I> for PythonSemantics {
    type FStrings<Voc: crate::domain::model_names::interface::NameBatchServicePort> =
        crate::domain::standard_format_spec::service::FStringWriter<
            I,
            Self::Nodes,
            crate::domain::spec_facts::service::SpecFactsService<I, Self::Nodes>,
            Voc,
        >;
    type Literals<Voc: crate::domain::model_names::interface::NameBatchServicePort> =
        LiteralWriter<I, Self::Nodes, Voc>;
    type Nodes = crate::domain::node::service::NodeService;
    type Builder = WorkerModel<I, ModelLexicalService>;
}

/// The worker's complete model graph, parameterized by its selected lexical reader.
type WorkerModel<I, L> = ModelBuilder<
    I,
    <L as ModelLexical>::Builder<I, ModelNamesService>,
    <Declarations<I, L> as ModelDeclarationsServicePort>::Builder<I, L, Declarations<I, L>>,
    <Definitions<I, L> as ModelDefinitionsServicePort>::Builder<
        I,
        L,
        Declarations<I, L>,
        ModelNamesService,
    >,
    <Resolution<I, L> as ModelResolutionServicePort>::Builder<I, L, Resolution<I, L>>,
    ModelScheduleService<I, L, Definitions<I, L>>,
    ModelFlowService<
        I,
        L,
        Definitions<I, L>,
        Declarations<I, L>,
        ModelFramesService<I>,
        ModelReachingService<
            I,
            L,
            Definitions<I, L>,
            Declarations<I, L>,
            ModelFramesService<I>,
            ModelNamesService,
        >,
    >,
    ModelNamesService,
    Definitions<I, L>,
>;

/// Bind all semantic stages once when linking a Python provider.
pub(crate) fn model_builder<I, L>(model: &ModelLookups<I, L>) -> WorkerModel<I, L>
where
    I: Instruments,
    L: ModelLexical<Builder<I, ModelNamesService> = LexicalBuilder<I, L, ModelNamesService>>
        + Clone,
{
    let instruments = model.instruments.clone();
    let names = model.names;
    let frames = ModelFramesService::new(instruments.clone());
    let lexical_pass = LexicalBuilder {
        lexical: model.lexical.clone(),
        names,
        instruments: instruments.clone(),
    };
    let declarations_pass = DeclarationsBuilder {
        lexical: model.lexical.clone(),
        binding_scopes: model.declarations.clone(),
        instruments: instruments.clone(),
    };
    let definitions_pass = DefinitionsBuilder {
        lexical: model.lexical.clone(),
        declarations: model.declarations.clone(),
        names,
        instruments: instruments.clone(),
    };
    let resolution_pass = ResolutionBuilder {
        lexical: model.lexical.clone(),
        resolution: model.resolution.clone(),
        instruments: instruments.clone(),
    };
    ModelBuilder {
        lexical: lexical_pass,
        declarations: declarations_pass,
        definitions: definitions_pass,
        resolution: resolution_pass,
        schedule: ModelScheduleService::new(
            model.lexical.clone(),
            model.definitions.clone(),
            instruments.clone(),
        ),
        flow: ModelFlowService::new(
            model.lexical.clone(),
            model.definitions.clone(),
            model.declarations.clone(),
            frames.clone(),
            ModelReachingService::new(
                model.lexical.clone(),
                model.definitions.clone(),
                model.declarations.clone(),
                frames,
                names,
                instruments.clone(),
            ),
            instruments.clone(),
        ),
        names,
        routing: model.definitions.clone(),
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
        dictionaries.clone(),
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
