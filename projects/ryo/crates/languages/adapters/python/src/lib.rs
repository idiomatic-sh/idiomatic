#![cfg_attr(doc, doc = include_str!("../README.md"))]
#![cfg_attr(not(doc), doc = env!("CARGO_PKG_DESCRIPTION"))]

pub(crate) mod inbound;
pub(crate) mod outbound;

mod composition;
mod domain;
pub mod settings;
mod types;

use composition::{
    build_project, format_syntax, indent_region, layout_facts, literal_expression_parsing,
    name_facts, semantic_syntax, standard,
};
use domain::annotation_evaluation::service::AnnotationEvaluationService;
use domain::binding_facts::interface::BindingFacts;
use domain::expression_shapes::service::ExpressionShapesService;
use domain::expression_types::service::ExpressionTypesService;
use domain::keyed_rows::interface::KeyedRows;
use domain::lexical_facts::interface::LexicalFacts;
use domain::lookup_path::interface::LookupPath;
use domain::model::service::ModelService;
use domain::model_declarations::interface::ModelDeclarations;
use domain::model_declarations::service::ModelDeclarationsService;
use domain::model_definitions::service::ModelDefinitionsService;
use domain::model_flow::service::ModelFlowService;
use domain::model_frames::service::ModelFramesService;
use domain::model_lexical::service::ModelLexicalService;
use domain::model_names::interface::ModelNames;
use domain::model_names::service::ModelNamesService;
use domain::model_reaching::service::ModelReachingService;
use domain::model_resolution::interface::ModelResolution;
use domain::model_resolution::service::ModelResolutionService;
use domain::model_schedule::service::ModelScheduleService;
use domain::model_view::service::ModelViewService;
use domain::model_view::types::ModelPasses;
use domain::name_facts::service::NameFactsService;
use domain::node::service::NodeService;
use domain::numeric_literals::service::NumericLiteralsService;
use domain::spec_facts::service::SpecFactsService;
use domain::standard_library::service::StandardLibraryService;
use domain::string_annotations::interface::StringAnnotations;
use domain::terminal_flow::service::TerminalFlowService;
use domain::type_facts::service::TypeFactsService;
use domain::unresolved_names::service::UnresolvedNamesService;
pub use types::PythonPoint;
use types::{PythonSemantics, SemanticProvider};

#[cfg(test)]
pub(crate) mod cases;

#[cfg(test)]
pub(crate) mod fixtures;

#[cfg(test)]
mod lib_test;

use crate::domain::fact_notes::service::FactNotesService;
use crate::domain::model_view::types::PythonWalk;
use crate::inbound::use_cases::walk::use_case::{WalkNotes, WalkPorts};
use crate::outbound::brace_format::factory::ruff_literal_braceformat;
use crate::outbound::format_syntax::factory::ruff_literal_cformat;
use crate::outbound::literal_expression::factory::ruff_string_annotation;
use crate::outbound::notes::factory::postcard;
use crate::outbound::syntax::factory::ruff_python_parser;
use crate::settings::parser_settings::value::PythonParserSettings;
use ryo_language::{FixedNamesError, Instruments, LanguageConnection, LanguageRegistration};

/// Compose field projections shared by the module and embedded annotation walkers.
fn node_fields<I>(instruments: I) -> impl domain::node_fields::interface::NodeFields + Send + Sync
where
    I: Instruments,
{
    domain::node_fields::service::NodeFieldsService::new(
        instruments.clone(),
        domain::expression_fields::service::ExpressionFieldsService::new(instruments),
    )
}

/// Share the lexical policies across whole fills, keyed lookups and annotations.
fn lexical_facts<I>(
    view: impl domain::model_view::interface::ReadModel + Clone + Send + Sync,
    names: impl ModelNames + Clone + Send + Sync,
    instruments: I,
) -> impl LexicalFacts + Clone + Send + Sync
where
    I: Instruments,
{
    let ports = domain::lexical_facts::types::LexicalPorts {
        view,
        labels: names.batch(),
        builtins: domain::qualification::service::QualificationService::new(
            domain::qualification::types::BuiltinInventory,
            names.clone(),
            instruments.clone(),
        ),
        origins: unresolved(&instruments),
    };
    domain::lexical_facts::service::LexicalFactsService::new(
        lexical_reader(&instruments),
        names.clone(),
        resolution(names, &instruments),
        NodeService,
        ryo_language::CellsService,
        ports,
        instruments,
    )
}

/// Select the namespace traversal for whole and keyed lookup rows.
fn lookup_paths<I>(
    facts: impl LexicalFacts + Send + Sync,
    names: impl ModelNames + Send + Sync,
    instruments: I,
) -> impl LookupPath + Send + Sync
where
    I: Instruments,
{
    domain::lookup_path::service::LookupPathService::new(
        facts,
        names,
        lexical_reader(&instruments),
        declarations(&instruments),
        definitions(&instruments),
        instruments,
    )
}

/// Use the same lexical and lookup policies for all flow facts.
fn binding_facts<I>(
    view: impl domain::model_view::interface::ReadModel + Clone + Send + Sync,
    facts: impl LexicalFacts + Send + Sync,
    paths: impl LookupPath + Send + Sync,
    names: impl ModelNames + Send + Sync,
    instruments: I,
) -> impl BindingFacts + Send + Sync
where
    I: Instruments,
{
    domain::binding_facts::service::BindingFactsService::new(
        view,
        facts,
        names,
        lexical_reader(&instruments),
        paths,
        instruments,
    )
}

/// Bind both demand modes to the same lexical and flow policies.
fn semantic_rows<I>(
    view: impl domain::model_view::interface::ReadModel + Clone + Send + Sync,
    lexical: impl LexicalFacts + Clone + Send + Sync,
    names: impl ModelNames + Clone + Send + Sync,
    diagnostics: impl ryo_language::DiagnosticRows + Send + Sync,
    instruments: I,
) -> impl KeyedRows + Send + Sync
where
    I: Instruments,
{
    let paths = lookup_paths(lexical.clone(), names.clone(), instruments.clone());
    let bindings = binding_facts(
        view.clone(),
        lexical.clone(),
        paths,
        names.clone(),
        instruments.clone(),
    );
    domain::keyed_rows::service::KeyedRowsService::new(
        view,
        lexical,
        bindings,
        names.clone(),
        NodeService,
        domain::keyed_rows::types::SyntaxReaders {
            diagnostics,
            layout: layout_facts(names.clone(), instruments.clone()),
            embedded: semantic_syntax(names, instruments.clone()),
        },
        instruments,
    )
}

/// Bind the keys pass and its preflight to the same provider kit.
fn keys_pass<I>(instruments: I) -> <PythonSemantics as SemanticProvider<I>>::KeyFacts
where
    I: Instruments,
{
    domain::key_facts::service::KeyFactsService::new(
        NodeService,
        ryo_language::KeysService,
        ModelService,
        domain::model::types::KeyTablePreparer {
            model: ModelService,
            instruments: instruments.clone(),
        },
        domain::constant_numbers::service::ConstantNumbersService::new(instruments.clone()),
        instruments,
    )
}

/// Bind the shapes pass and its preflight to the same provider kit.
fn shapes_pass<I>(instruments: I) -> <PythonSemantics as SemanticProvider<I>>::ShapeFacts
where
    I: Instruments,
{
    domain::shape_facts::service::ShapeFactsService::new(
        NodeService,
        ryo_language::KeysService,
        ModelService,
        domain::model::types::KeyTablePreparer {
            model: ModelService,
            instruments: instruments.clone(),
        },
        domain::labels::service::LabelsService,
        shape_rows(instruments.clone()),
        instruments,
    )
}

/// Bind numeric decoding and projection to the selected worker.
fn numeric_literals<I>(instruments: I) -> <PythonSemantics as SemanticProvider<I>>::Numbers
where
    I: Instruments,
{
    NumericLiteralsService::new(
        NodeService,
        model_names(&instruments),
        ryo_language::DecodedService,
        instruments,
    )
}

/// Bind payload decoding and projection to the selected worker.
fn literal_facts<I>(instruments: I) -> <PythonSemantics as SemanticProvider<I>>::LiteralFacts
where
    I: Instruments,
{
    domain::literal_facts::service::LiteralFactsService::new(
        NodeService,
        model_names(&instruments),
        unresolved(&instruments),
        instruments,
    )
}

/// Formatting projection selected with the walk vocabulary.
type FormatSpec<I, W> = domain::standard_format_spec::service::StandardFormatSpecService<
    I,
    NodeService,
    SpecFactsService<I, NodeService>,
    <PythonSemantics as SemanticProvider<I>>::LiteralFacts,
    W,
    Unresolved<I>,
>;

/// Select the grammar projection for brace and interpolated strings.
fn format_spec<I, W>(names: W, instruments: I) -> FormatSpec<I, W>
where
    I: Instruments,
{
    domain::standard_format_spec::service::StandardFormatSpecService::new(
        NodeService,
        SpecFactsService::new(NodeService, instruments.clone()),
        literal_facts(instruments.clone()),
        names,
        unresolved(&instruments),
        instruments,
    )
}

/// Choose the manifest role policy for the project and walk.
fn language<I>(instruments: I) -> <PythonSemantics as SemanticProvider<I>>::Language
where
    I: Instruments,
{
    domain::language::service::LanguageService::new(
        ryo_language::FilesService::new(instruments.clone()),
        instruments,
    )
}

/// Bind expression shapes to the provider kit.
fn shape_rows<I>(instruments: I) -> <PythonSemantics as SemanticProvider<I>>::ExpressionShapes
where
    I: Instruments,
{
    ExpressionShapesService::new(NodeService, instruments)
}

/// Bind expression types to the provider kit.
fn type_rows<I>(instruments: I) -> <PythonSemantics as SemanticProvider<I>>::ExpressionTypes
where
    I: Instruments,
{
    ExpressionTypesService::new(NodeService, model_names(&instruments), instruments)
}

/// Concrete worker graph selected for Python at the provider root.
type ProviderWalk<I, S, N, B, F, L, R, A, W, J> = PythonWalk<
    WalkPorts<
        S,
        N,
        I,
        B,
        F,
        L,
        <PythonSemantics as SemanticProvider<I>>::Builder,
        ryo_language::FillService<I, ryo_language::CatalogService, R>,
        A,
        domain::raw_format::service::RawFormatService<I, NodeService, W, Percent<I, W>>,
        Percent<I, W>,
        domain::literal_expression_parsing::service::LiteralExpressionParsingService<
            I,
            NodeService,
            W,
        >,
        FormatSpec<I, W>,
        J,
    >,
>;
/// The selected percent-format projection.
type Percent<I, W> = domain::format_syntax::service::FormatSyntaxService<I, NodeService, W>;

/// Bind the syntax worker and its semantic passes for both entry points.
fn build_walk<I, W>(
    settings: PythonParserSettings,
    instruments: I,
    names: W,
    diagnostics: impl ryo_language::DiagnosticRows + Send + Sync + 'static,
) -> ProviderWalk<
    I,
    impl outbound::syntax::interface::SyntaxPort<I>,
    impl outbound::notes::interface::NotesPort,
    impl outbound::brace_format::interface::BraceFormatPort,
    impl outbound::format_syntax::interface::FormatSyntaxPort,
    impl outbound::literal_expression::interface::LiteralExpressionPort,
    impl KeyedRows + Send + Sync,
    impl StringAnnotations + Send + Sync,
    W,
    impl domain::indent_region::interface::IndentRegion + Send + Sync,
>
where
    I: Instruments,
    W: ModelNames + Clone + Send + Sync + 'static,
{
    let builder = model_builder(instruments.clone());
    let lexical = lexical_facts(builder.clone(), names.clone(), instruments.clone());
    let readers = semantic_rows(
        builder.clone(),
        lexical.clone(),
        names.clone(),
        diagnostics,
        instruments.clone(),
    );
    let percent = format_syntax(names.clone(), instruments.clone());
    PythonWalk {
        ports: WalkPorts {
            fills: ryo_language::FillService::with_readers(
                ryo_language::CatalogService,
                instruments.clone(),
                readers,
            ),
            nodes: NodeService,
            children: domain::node_categories::service::NodeCategoriesService::new(
                instruments.clone(),
            ),
            unresolved: unresolved(&instruments),
            lexical: lexical_reader(&instruments),
            shape_rows: shape_rows(instruments.clone()),
            type_rows: type_rows(instruments.clone()),
            name_facts: name_facts(instruments.clone()),
            standard: standard(instruments.clone()),
            indexer: NodeService,
            identifiers: domain::node::types::IdentifierWriter {
                nodes: NodeService,
                instruments: instruments.clone(),
            },
            format_spec: format_spec(names.clone(), instruments.clone()),
            numbers: numeric_literals(instruments.clone()),
            literals: literal_facts(instruments.clone()),
            evaluations: AnnotationEvaluationService::new(NodeService, instruments.clone()),
            terminals: domain::terminal_facts::service::TerminalFactsService::new(
                NodeService,
                model_names(&instruments),
                TerminalFlowService::new(instruments.clone()),
                instruments.clone(),
            ),
            shapes: shapes_pass(instruments.clone()),
            keys: keys_pass(instruments.clone()),
            renderer: domain::rendering::service::RenderingService::new(instruments.clone()),
            types: TypeFactsService::new(
                NodeService,
                literal_facts(instruments.clone()),
                type_rows(instruments.clone()),
                instruments.clone(),
            ),
            indentation: indent_region(names.clone(), instruments.clone()),
            annotations: domain::string_annotations::service::StringAnnotationsService::new(
                builder.clone(),
                lexical,
                lexical_reader(&instruments),
                semantic_syntax(names.clone(), instruments.clone()),
                instruments.clone(),
            ),
            builder,
            language: language(instruments.clone()),
            settings,
            syntax: ruff_python_parser(
                settings,
                instruments.clone(),
                node_fields(instruments.clone()),
            ),
            notes: WalkNotes {
                facts: FactNotesService::new(instruments.clone()),
                codec: postcard(instruments.clone()),
            },
            instruments: instruments.clone(),
            brace_format: ruff_literal_braceformat(instruments.clone()),
            raw_format: domain::raw_format::service::RawFormatService::new(
                NodeService,
                names.clone(),
                percent.clone(),
                instruments.clone(),
            ),
            percent: percent.clone(),
            literal_writer: literal_expression_parsing(names, instruments.clone()),
            format_syntax: ruff_literal_cformat(percent, instruments.clone()),
            literal_expression: ruff_string_annotation(instruments),
        },
    }
}

/// Links Python with default (`Latest`) parser settings and the caller's measuring kit.
///
/// # Errors
///
/// Returns `FixedNamesError` if Python's fixed vocabulary contains an empty or duplicate entry.
pub fn linked<I>(instruments: I) -> Result<LanguageConnection<I>, FixedNamesError>
where
    I: Instruments,
{
    linked_with_settings(PythonParserSettings::default(), instruments)
}

/// Links Python with explicit parser settings and the caller's measuring kit.
///
/// # Errors
///
/// Returns `FixedNamesError` if Python's fixed vocabulary contains an empty or duplicate entry.
pub fn linked_with_settings<I>(
    settings: PythonParserSettings,
    instruments: I,
) -> Result<LanguageConnection<I>, FixedNamesError>
where
    I: Instruments,
{
    let walk = build_walk(
        settings,
        instruments.clone(),
        model_names(&instruments),
        ryo_language::DiagnosticRowsService::new(ryo_language::CellsService, instruments.clone()),
    );
    let project = build_project(instruments.clone());
    ryo_language::link!(
        domain::language::constants::NAME,
        walk: walk,
        project: project,
        manifests: inbound::use_cases::project::use_case::PythonManifests,
        dictionaries: ryo_language::DictionaryFactory::new(instruments.clone()),
        instruments: instruments,
    )
}

/// Registers Python's concrete walk and project reader with `registrar` using default settings.
///
/// # Errors
///
/// Returns `FixedNamesError` if Python's fixed vocabulary contains an empty or duplicate entry.
pub fn register<I, R>(
    instruments: I,
    dictionaries: impl ryo_language::Dictionaries<Instruments = I>,
    registrar: &mut R,
) -> Result<R::Registered, FixedNamesError>
where
    I: Instruments,
    R: LanguageRegistration<I>,
{
    register_with_settings(
        PythonParserSettings::default(),
        instruments,
        dictionaries,
        registrar,
    )
}

/// Registers Python's concrete walk and project reader with `registrar` using explicit settings.
///
/// # Errors
///
/// Returns `FixedNamesError` if Python's fixed vocabulary contains an empty or duplicate entry.
pub fn register_with_settings<I, R>(
    settings: PythonParserSettings,
    instruments: I,
    dictionaries: impl ryo_language::Dictionaries<Instruments = I>,
    registrar: &mut R,
) -> Result<R::Registered, FixedNamesError>
where
    I: Instruments,
    R: LanguageRegistration<I>,
{
    let walk = build_walk(
        settings,
        instruments.clone(),
        model_names(&instruments),
        ryo_language::DiagnosticRowsService::new(ryo_language::CellsService, instruments.clone()),
    );
    let project = build_project(instruments.clone());
    ryo_language::link!(
        domain::language::constants::NAME,
        walk: walk,
        project: project,
        manifests: inbound::use_cases::project::use_case::PythonManifests,
        dictionaries: dictionaries,
        instruments: instruments,
        register: registrar,
    )
}

impl<I: Instruments> SemanticProvider<I> for PythonSemantics {
    type AnnotationEvaluation = AnnotationEvaluationService<I, NodeService>;
    type ShapeFacts = domain::shape_facts::service::ShapeFactsService<
        I,
        NodeService,
        ryo_language::KeysService,
        ModelService,
        <ModelService as domain::model::interface::Model>::Preparer<I>,
        domain::labels::service::LabelsService,
        Self::ExpressionShapes,
    >;
    type KeyFacts = domain::key_facts::service::KeyFactsService<
        I,
        NodeService,
        ryo_language::KeysService,
        ModelService,
        <ModelService as domain::model::interface::Model>::Preparer<I>,
        domain::constant_numbers::service::ConstantNumbersService<I>,
    >;
    type TypeFacts = TypeFactsService<I, NodeService, Self::LiteralFacts, Self::ExpressionTypes>;
    type TerminalFacts = domain::terminal_facts::service::TerminalFactsService<
        I,
        NodeService,
        Names<I>,
        TerminalFlowService<I>,
    >;
    type Nodes = NodeService;
    type Children = domain::node_categories::service::NodeCategoriesService<I>;
    type Unresolved = Unresolved<I>;
    type Lexical = Lexical<I>;
    type ExpressionShapes = ExpressionShapesService<I, NodeService>;
    type ExpressionTypes = ExpressionTypesService<I, NodeService, Names<I>>;
    type NameFacts = NameFactsService<I, NodeService>;
    type StandardLibrary = StandardLibraryService<I, NodeService, Self::NameFacts>;
    type Indexer = NodeService;
    type Identifiers = <NodeService as domain::node::interface::Node>::Writer<I>;
    type Language = domain::language::service::LanguageService<I, ryo_language::FilesService<I>>;
    type Numbers = NumericLiteralsService<I, NodeService, Names<I>, ryo_language::DecodedService>;
    type LiteralFacts = domain::literal_facts::service::LiteralFactsService<
        I,
        NodeService,
        Names<I>,
        Unresolved<I>,
    >;
    type Builder = ModelViewService<Self::Passes, I>;
    type Passes = ModelPasses<
        Lexical<I>,
        <Declarations<I> as ModelDeclarations>::Builder,
        Definitions<I>,
        <Resolution<I, Names<I>> as ModelResolution>::Builder,
        ModelScheduleService<I, Lexical<I>, Definitions<I>>,
        ModelFlowService<
            I,
            Lexical<I>,
            Definitions<I>,
            Declarations<I>,
            ModelFramesService<I>,
            ModelReachingService<
                I,
                Lexical<I>,
                Definitions<I>,
                Declarations<I>,
                ModelFramesService<I>,
                Names<I>,
            >,
        >,
        Names<I>,
        Definitions<I>,
    >;
}

/// Selected dictionary terms for unresolved imports and expressions.
type Unresolved<I> = UnresolvedNamesService<ryo_language::TermsService, I>;
/// Selected name and lexical policies.
type Names<I> = ModelNamesService<domain::qualification::types::BuiltinInventory, Unresolved<I>, I>;

/// Lexical pass and scope reader for this provider.
type Lexical<I> = ModelLexicalService<I, Names<I>>;

/// Select the Python reasons for unresolved names.
fn unresolved<I>(kit: &I) -> Unresolved<I>
where
    I: Instruments,
{
    UnresolvedNamesService::new(ryo_language::TermsService, kit.clone())
}

/// Use the same builtin inventory as the lexical projections.
fn model_names<I>(kit: &I) -> Names<I>
where
    I: Instruments,
{
    ModelNamesService::new(
        domain::qualification::types::BuiltinInventory,
        unresolved(kit),
        kit.clone(),
    )
}

/// Bind file interning before traversing any syntax.
fn lexical_reader<I>(kit: &I) -> Lexical<I>
where
    I: Instruments,
{
    ModelLexicalService::new(model_names(kit), kit.clone())
}
/// Shared semantic policies chosen once for every model consumer.
type Declarations<I> = ModelDeclarationsService<Lexical<I>, I>;

/// Definition index and nonlocal routing policy.
type Definitions<I> = ModelDefinitionsService<Lexical<I>, Declarations<I>, Names<I>, I>;

/// Resolution policy for model and row lookups.
type Resolution<I, N> = ModelResolutionService<Lexical<I>, Declarations<I>, Definitions<I>, N, I>;

/// Bind scope redirects to lexical traversal.
fn declarations<I>(kit: &I) -> Declarations<I>
where
    I: Instruments,
{
    ModelDeclarationsService::new(lexical_reader(kit), kit.clone())
}

/// Bind the definition index to the shared scoping rules.
fn definitions<I>(kit: &I) -> Definitions<I>
where
    I: Instruments,
{
    ModelDefinitionsService::new(
        lexical_reader(kit),
        declarations(kit),
        model_names(kit),
        kit.clone(),
    )
}

/// Use the same scope and definition rules for every resolution request.
fn resolution<I, N>(names: N, kit: &I) -> Resolution<I, N>
where
    I: Instruments,
    N: ModelNames,
{
    ModelResolutionService::new(
        lexical_reader(kit),
        declarations(kit),
        definitions(kit),
        names,
        kit.clone(),
    )
}

/// Bind all semantic stages once when linking a Python provider.
fn model_builder<I>(instruments: I) -> <PythonSemantics as SemanticProvider<I>>::Builder
where
    I: Instruments,
{
    ModelViewService::new(model_passes(&instruments), instruments)
}

/// Select all semantic passes for the production worker and its substitution tests.
fn model_passes<I>(instruments: &I) -> <PythonSemantics as SemanticProvider<I>>::Passes
where
    I: Instruments,
{
    let resolution = resolution(model_names(instruments), instruments);
    let lexical = lexical_reader(instruments);
    let declarations = declarations(instruments);
    let definitions = definitions(instruments);
    let names = model_names(instruments);
    let frames = ModelFramesService::new(instruments.clone());
    ModelPasses {
        lexical: lexical.clone(),
        declarations: declarations.clone().into_pass(),
        definitions: definitions.clone(),
        resolution: resolution.into_pass(),
        schedule: ModelScheduleService::new(
            lexical.clone(),
            definitions.clone(),
            instruments.clone(),
        ),
        flow: ModelFlowService::new(
            lexical.clone(),
            definitions.clone(),
            declarations.clone(),
            frames.clone(),
            ModelReachingService::new(
                lexical,
                definitions.clone(),
                declarations.clone(),
                frames,
                names.clone(),
                instruments.clone(),
            ),
            instruments.clone(),
        ),
        names,
        routing: definitions,
    }
}
