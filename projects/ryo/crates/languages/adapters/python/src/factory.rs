//! Link or register this provider with caller-supplied dependencies.

use crate::domain::lexical_facts::interface::LexicalFactsServicePort;
use crate::domain::literal_facts::service::LiteralWriter;
use crate::domain::model_lexical::interface::ModelLexical;
use crate::domain::model_lexical::service::ModelLexicalService;
use crate::domain::module_context::interface::ModuleContextServicePort as _;
use crate::domain::name_facts::service::CallArgumentWriter;
use crate::domain::numeric_literals::service::NumericLiteralWriter;
use crate::domain::relations::collections::relations as rows;
use crate::domain::standard_library::service::StandardImportWriter;
use crate::domain::unresolved_names::interface::UnresolvedNames;
use crate::domain::unresolved_names::service::UnresolvedNamesService;
use crate::domain::unresolved_names::types::Unresolved;

use std::sync::Arc;

use crate::types::{PythonSemantics, SemanticProvider};

use crate::domain::model_declarations::interface::ModelDeclarationsServicePort;
use crate::domain::model_declarations::service::ModelDeclarationsService;
use crate::domain::model_definitions::interface::ModelDefinitionsServicePort;
use crate::domain::model_definitions::service::ModelDefinitionsService;
use crate::domain::model_flow::service::ModelFlowService;
use crate::domain::model_frames::service::ModelFramesService;
use crate::domain::model_names::service::ModelNamesService;
use crate::domain::model_reaching::service::ModelReachingService;
use crate::domain::model_resolution::interface::ModelResolutionServicePort;
use crate::domain::model_resolution::service::ModelResolutionService;
use crate::domain::model_schedule::service::ModelScheduleService;
use crate::domain::model_view::types::ModelBuilder;
use crate::domain::packages::types::MetadataDemand;
use crate::domain::terminal_facts::service::TerminalFactsService;
use crate::inbound::use_cases::project::factory as project_factory;
use crate::inbound::use_cases::project::service::{ProjectPorts, ReaderFactory};
#[cfg(test)]
use crate::inbound::use_cases::walk::readers::fills::interface::FillsServicePort;
use crate::inbound::use_cases::walk::readers::fills::interface::RelationReadersServicePort;
use crate::outbound::manifest_reading::adapters::{pep621, pip, pipenv, poetry, uv};
use crate::outbound::manifest_reading::interface::{ManifestReadingOutboundPort, RequirementPorts};
use crate::outbound::manifest_reading::types::{AvailableManifests, Claim, ManifestRead};
use crate::outbound::module_context::adapters::filesystem;
use crate::types::ModelLookups;
use rows::annotation_evaluation;
use ryo_language::project::interface::ProjectUseCase;
use ryo_language::{BoundWalkServicePort as _, TextRoles, WalkDependenciesServicePort};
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

/// Bind the selected inputs once and construct a walk for each reader.
pub(crate) fn build_walk<I, D, Words, Lookup, Cells, Diagnostics>(
    instruments: I,
    dependencies: D,
) -> impl ryo_language::WalkFactoryServicePort<
    Worker: ryo_language::walk::interface::WalkProviderServicePort<
        Instruments = I,
        Scratch = crate::inbound::use_cases::walk::use_case::PythonWalkScratch,
    >,
>
where
    I: Instruments,
    D: WalkDependenciesServicePort<I>,
    D::Worker: Fn(I) -> TextRoles<Words, Lookup, Cells, (), Diagnostics, crate::settings::Settings>
        + Send
        + Sync
        + 'static,
    Words: ryo_language::Dictionaries<Instruments = I>,
    Lookup: ryo_language::TreeLookup,
    Cells: ryo_language::Cells + Clone + Send + Sync + 'static,
    Diagnostics: ryo_language::DiagnosticRows + Send + Sync + 'static,
{
    let selected = D::Bound::from((
        dependencies,
        (
            crate::outbound::syntax::adapters::ruff_python_parser::factory::new,
            crate::domain::language::factory::new,
            crate::domain::syntax::factory::new,
            crate::inbound::use_cases::walk::readers::fills::factory::new,
            crate::outbound::notes::adapters::postcard::factory::new,
            crate::outbound::brace_format::adapters::ruff_literal_braceformat::factory::new,
            crate::outbound::format_syntax::adapters::ruff_literal_cformat::factory::new,
            crate::outbound::literal_expression::adapters::ruff_string_annotation::factory::new,
            crate::domain::node::factory::new,
            crate::domain::labels::factory::new,
            crate::domain::model_declarations::factory::new,
            crate::domain::model_definitions::factory::new,
            crate::domain::model_resolution::factory::new,
            crate::domain::model_lexical::factory::new,
            crate::domain::model_view::factory::new,
            crate::domain::model_names::factory::new,
            crate::domain::unresolved_names::factory::new,
            crate::domain::qualification::factory::new,
            crate::domain::lexical_facts::factory::new,
            crate::domain::literal_facts::factory::new,
            crate::domain::rendering::factory::new,
            crate::domain::spec_facts::factory::new,
            crate::domain::token_links::factory::new,
            crate::domain::layout_facts::factory::new,
            crate::domain::indent_region::factory::new,
            crate::domain::format_syntax::factory::new,
            crate::domain::raw_format::factory::new,
            crate::domain::literal_expression_parsing::factory::new,
            crate::domain::standard_format_spec::factory::new,
            crate::domain::type_facts::factory::new,
            crate::domain::expression_fields::factory::new,
            crate::domain::node_fields::factory::new,
            crate::domain::string_annotations::factory::new,
            crate::domain::semantic_syntax::factory::new,
            crate::domain::fact_notes::factory::new,
            crate::domain::brace_grammar::factory::new,
            crate::domain::percent_grammar::factory::new,
            build_readers,
        ),
    ));
    move || crate::inbound::use_cases::walk::factory::new(instruments.clone(), selected.parts())
}

/// Select one vocabulary for the walk's qualified origins and the project's unnamed requirements.
const fn unresolved_names() -> impl UnresolvedNames + Send + Sync + 'static {
    UnresolvedNamesService
}

#[cfg(test)]
/// Select the same wire format for lexical facts and named columns.
const fn cells() -> impl ryo_language::Cells + Clone + Send + Sync + 'static {
    ryo_language::CellsService
}

#[cfg(test)]
/// Assemble relation readers for an indexed file.
pub(crate) fn direct_walk<Q, I, L, S, Voc, Diag>(
    lookup: Q,
    spelling: Voc,
    diagnostics: Diag,
    model: &ModelLookups<I, S>,
    nodes: <PythonSemantics as SemanticProvider<I>>::Nodes,
    lexical: Arc<L>,
) -> crate::types::PythonWalk<
    I,
    impl FillsServicePort<I> + use<Q, Diag, Voc, I, L, S>,
    impl crate::domain::indent_region::interface::IndentRegionServicePort
    + Send
    + Sync
    + 'static
    + use<Q, Diag, Voc, I, L, S>,
    Voc,
    impl ryo_language::walk::interface::SyntaxServicePort
    + Send
    + Sync
    + 'static
    + use<Q, Diag, Voc, I, L, S>,
    impl crate::domain::rendering::interface::RenderingServicePort<Instruments = I>
    + Send
    + Sync
    + 'static
    + use<Q, Diag, Voc, I, L, S>,
>
where
    Diag: ryo_language::DiagnosticRows + Send + Sync + 'static,
    Voc: crate::domain::model_names::interface::NameBatchServicePort,
    I: Instruments,
    S: ModelLexical + Clone + Send + Sync + 'static,
    L: LexicalFactsServicePort + Send + Sync + 'static,
    Q: ryo_language::TreeLookup,
{
    let instruments = model.instruments.clone();
    let literals = LiteralWriter::new(spelling.clone(), nodes, instruments.clone());
    let vocabulary = crate::domain::syntax::factory::new(
        instruments.clone(),
        cells(),
        lookup.clone(),
        crate::domain::labels::factory::new(instruments.clone()),
        crate::inbound::use_cases::walk::use_case::fixed_names(),
    );
    let readers = build_readers(
        lookup,
        spelling.clone(),
        diagnostics,
        model,
        nodes,
        literals.clone(),
        lexical,
    );
    let links = crate::domain::token_links::factory::new(instruments.clone());
    let layout = crate::domain::layout_facts::factory::new(nodes, links, instruments.clone());
    crate::types::PythonWalk {
        vocabulary,
        renderer: crate::domain::rendering::factory::new(spelling.clone(), instruments.clone()),
        nodes,
        indentation: crate::domain::indent_region::factory::new(
            spelling,
            nodes,
            layout,
            cells(),
            instruments.clone(),
        ),
        fills: crate::inbound::use_cases::walk::readers::fills::factory::new(
            instruments.clone(),
            readers,
        ),
        literals,
        instruments,
    }
}

#[cfg(test)]
/// Select lexical projections for both the relation readers and typing forms.
pub(crate) fn lexical_facts<I, G, S, Voc>(
    spelling: Voc,
    nodes: G,
    model: &ModelLookups<I, S>,
) -> Arc<impl LexicalFactsServicePort + Send + Sync + 'static + use<Voc, I, G, S>>
where
    Voc: crate::domain::model_names::interface::NameBatchServicePort,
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
pub(crate) fn semantic_rows<I, G, L, N, S, Voc>(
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
    Voc: crate::domain::model_names::interface::NameBatchServicePort,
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
        spelling,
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
pub(crate) fn build_readers<Q, I, L, S, Voc, Diag>(
    lookup: Q,
    spelling: Voc,
    diagnostics: Diag,
    model: &ModelLookups<I, S>,
    nodes: <PythonSemantics as SemanticProvider<I>>::Nodes,
    literals: <PythonSemantics as SemanticProvider<I>>::Literals<Voc>,
    lexical: Arc<L>,
) -> impl RelationReadersServicePort<I> + use<Q, Diag, Voc, I, L, S>
where
    Diag: ryo_language::DiagnosticRows + Send + Sync + 'static,
    Voc: crate::domain::model_names::interface::NameBatchServicePort,
    I: Instruments,
    S: ModelLexical + Clone + Send + Sync + 'static,
    L: LexicalFactsServicePort + Send + Sync + 'static,
    Q: ryo_language::TreeLookup,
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
    let vocabulary = spelling.clone();
    let arguments = || CallArgumentWriter::new(vocabulary.clone(), nodes, kit.clone());
    let evaluation = crate::domain::annotation_evaluation::factory::new(nodes, kit.clone());
    let syntax = crate::domain::semantic_syntax::factory::new(spelling.clone(), nodes, kit.clone());
    let shapes = crate::domain::expression_shapes::factory::new(nodes, kit.clone());
    let types = crate::domain::expression_types::factory::new(spelling.clone(), nodes, kit.clone());
    let numbers = crate::domain::constant_numbers::factory::new(kit.clone());
    let keys =
        crate::domain::key_facts::factory::new(spelling.clone(), nodes, numbers, kit.clone());
    let words = || spelling.clone();
    let kit_copy = || kit.clone();
    let binding = || Arc::clone(&bindings);
    let key = || Arc::clone(&keyed);
    let names = || Arc::clone(&lexical);
    let shape_facts = crate::domain::shape_facts::service::ShapeFactsService::new(
        lookup.clone(),
        words(),
        nodes,
        kit_copy(),
    );
    let features = rows::compiler_feature::factory::new(lookup.clone(), words(), kit_copy());
    let annotations = annotation_evaluation::factory::new(lookup, words(), kit_copy(), evaluation);
    crate::inbound::use_cases::walk::readers::fills::interface::Readers {
        binding_event: rows::binding_event::factory::new(kit_copy(), binding()),
        binding_resolution: rows::binding_resolution::factory::new(kit_copy(), binding()),
        binding_use: rows::binding_use::factory::new(kit_copy(), binding()),
        annotation_evaluation: annotations,
        compiler_feature: features,
        defines: rows::defines::factory::new(kit_copy(), names()),
        embedded_expression: rows::embedded_expression::factory::new(kit_copy(), syntax),
        function_terminal: rows::function_terminal::factory::new(
            TerminalFactsService::new(words(), nodes, kit_copy()),
            kit_copy(),
        ),
        implicit_symbol: rows::implicit_symbol::factory::new(kit_copy(), names()),
        language_target: rows::language_target::factory::new(kit_copy()),
        qualified_name: rows::qualified_name::factory::new(kit_copy(), names()),
        source_location: rows::source_location::factory::new(kit_copy(), nodes, layout()),
        syntax_error: rows::syntax_error::factory::new(kit_copy(), diagnostics),
        binding_read: rows::binding_read::factory::new(kit_copy(), binding(), key()),
        binding_shadow: rows::binding_shadow::factory::new(kit_copy(), binding(), key()),
        constant_key: rows::constant_key::factory::new(kit_copy(), nodes, keys),
        expression_shape: rows::expression_shape::factory::new(shape_facts, kit_copy(), shapes),
        expression_type: rows::expression_type::factory::new(kit_copy(), types),
        function: rows::function::factory::new(words(), kit_copy(), nodes),
        inherits: rows::inherits::factory::new(words(), kit_copy(), nodes),
        lookup_scope: rows::lookup_scope::factory::new(kit_copy(), bindings, key()),
        reference: rows::reference::factory::new(kit_copy(), names(), key()),
        resolves: rows::resolves::factory::new(kit_copy(), names(), key()),
        scope: rows::scope::factory::new(kit_copy(), lexical, keyed),
        token_link: rows::token_link::factory::new(
            words(),
            kit_copy(),
            nodes,
            links.clone(),
            layout(),
        ),
        annotates: rows::annotates::factory::new(words(), kit_copy(), nodes, children()),
        assigns: rows::assigns::factory::new(kit_copy(), nodes, children()),
        static_call: rows::static_call::factory::new(words(), kit_copy(), nodes, children()),
        bytes_literal: rows::bytes_literal::factory::new(kit_copy(), literals.clone()),
        call_argument: rows::call_argument::factory::new(kit_copy(), arguments()),
        comment: rows::comment::factory::new(words(), kit_copy(), nodes, layout()),
        decorates: rows::decorates::factory::new(words(), kit_copy(), nodes, arguments()),
        identifier: rows::identifier::factory::new(
            kit_copy(),
            crate::domain::node::types::IdentifierWriter {
                nodes,
                instruments: kit_copy(),
                spelling: words(),
            },
        ),
        interpolated_string_literal: rows::interpolated_string_literal::factory::new(
            kit_copy(),
            literals.clone(),
        ),
        literal_properties: rows::literal_properties::factory::new(kit_copy(), literals.clone()),
        numeric_literal: rows::numeric_literal::factory::new(
            kit_copy(),
            NumericLiteralWriter::new(words(), nodes, kit_copy()),
        ),
        parameter: rows::parameter::factory::new(words(), kit_copy(), nodes, arguments()),
        standard_library_import: rows::standard_library_import::factory::new(
            kit_copy(),
            StandardImportWriter::new(words(), nodes, kit_copy(), arguments()),
        ),
        static_import: rows::static_import::factory::new(spelling, kit_copy(), nodes, arguments()),
        string_literal: rows::string_literal::factory::new(kit, literals),
    }
}

/// Compose the Python project reader and its manifest adapters.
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

#[cfg(test)]
/// Bind a single set of lookups for all consumers on the worker.
pub(crate) fn model_lookups<I, L>(lexical: L, instruments: I) -> ModelLookups<I, L>
where
    I: Instruments,
    L: ModelLexical + Clone,
{
    crate::domain::model_lexical::factory::new(
        lexical,
        instruments,
        crate::domain::model_declarations::factory::new,
        crate::domain::model_definitions::factory::new,
        crate::domain::model_resolution::factory::new,
    )
}
/// Providers bound once for both the whole-file passes and the relation readers.
type Declarations<I, L> = ModelDeclarationsService<I, L>;
/// Indexed definitions with the same declaration rules.
type Definitions<I, L> = ModelDefinitionsService<I, L, Declarations<I, L>>;
/// Resolution over the worker's namespace and definition indexes.
type Resolution<I, L> = ModelResolutionService<
    I,
    L,
    Declarations<I, L>,
    Definitions<I, L>,
    <PythonSemantics as SemanticProvider<I>>::Names,
>;

/// The worker's complete model graph, parameterized by its selected lexical reader.
type WorkerModel<I, L> = ModelBuilder<
    I,
    <L as ModelLexical>::Builder<I, <PythonSemantics as SemanticProvider<I>>::Names>,
    <Declarations<I, L> as ModelDeclarationsServicePort>::Builder<I, L, Declarations<I, L>>,
    <Definitions<I, L> as ModelDefinitionsServicePort>::Builder<
        I,
        L,
        Declarations<I, L>,
        <PythonSemantics as SemanticProvider<I>>::Names,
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
            <PythonSemantics as SemanticProvider<I>>::Names,
        >,
    >,
    <PythonSemantics as SemanticProvider<I>>::Names,
    Definitions<I, L>,
>;

impl<I: Instruments> SemanticProvider<I> for PythonSemantics {
    type Declarations<L: ModelLexical> = Declarations<I, L>;
    type Definitions<L: ModelLexical> = Definitions<I, L>;
    type ModelResolution<L: ModelLexical + Clone> = Resolution<I, L>;
    type Stages<L: ModelLexical> = WorkerModel<I, L>;
    type Literals<Voc: crate::domain::model_names::interface::NameBatchServicePort> =
        LiteralWriter<I, Self::Nodes, Voc>;
    type Nodes = crate::domain::node::service::NodeService;
    type Names = ModelNamesService;
    type Builder = WorkerModel<I, ModelLexicalService>;
}

/// Registers Python's concrete walk and project reader with `registrar`.
///
/// # Errors
///
/// Returns `FixedNamesError` if Python's fixed vocabulary contains an empty or duplicate entry.
pub fn new<I, F, C, R, D, Words, Lookup, Cells, Diagnostics>(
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
    D::Worker: Fn(I) -> TextRoles<Words, Lookup, Cells, (), Diagnostics, crate::settings::Settings>
        + Send
        + Sync
        + 'static,
    Words: ryo_language::Dictionaries<Instruments = I>,
    Lookup: ryo_language::TreeLookup,
    Cells: ryo_language::Cells + Clone + Send + Sync + 'static,
    Diagnostics: ryo_language::DiagnosticRows + Send + Sync + 'static,
    R: ryo_language::LanguageRegistration<I>,
{
    let project_inputs = dependencies.project();
    let walk = build_walk(instruments.clone(), dependencies);
    let project = build_project(instruments.clone(), project_inputs);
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
