//! Syntax and model policies selected by the Python provider root.
use crate::domain;
use crate::domain::model_names::interface::ModelNames;
use crate::domain::name_facts::service::NameFactsService;
use crate::domain::node::service::NodeService;
use crate::domain::node::types::RowProjection;
use crate::domain::standard_library::service::StandardLibraryService;
use crate::types::{PythonSemantics, SemanticProvider};
use domain::annotation_evaluation::service::AnnotationEvaluationService;
use domain::expression_shapes::service::ExpressionShapesService;
use domain::expression_types::service::ExpressionTypesService;
use domain::model::service::ModelService;
use domain::model_declarations::interface::ModelDeclarations;
use domain::model_declarations::service::ModelDeclarationsService;
use domain::model_definitions::service::ModelDefinitionsService;
use domain::model_flow::service::ModelFlowService;
use domain::model_frames::service::ModelFramesService;
use domain::model_lexical::service::ModelLexicalService;
use domain::model_names::service::ModelNamesService;
use domain::model_reaching::service::ModelReachingService;
use domain::model_resolution::interface::ModelResolution;
use domain::model_resolution::service::ModelResolutionService;
use domain::model_schedule::service::ModelScheduleService;
use domain::model_view::service::ModelViewService;
use domain::model_view::types::ModelPasses;
use domain::numeric_literals::service::NumericLiteralsService;
use domain::terminal_flow::service::TerminalFlowService;
use domain::type_facts::service::TypeFactsService;
use domain::unresolved_names::service::UnresolvedNamesService;
use ryo_language::Instruments;
/// Token traversal and row projection for the selected vocabulary.
type Layout<I, W> = domain::layout_facts::service::LayoutFactsService<
    I,
    NodeService,
    domain::token_links::service::TokenLinksService<I, NodeService, W>,
>;

/// Named indentation projection over the same physical layout policy.
type Indentation<I, W> = domain::indent_region::service::IndentRegionService<
    I,
    Layout<I, W>,
    NodeService,
    ryo_language::CellsService,
>;

/// Syntax and vocabulary for all row writers in a linked walk.
fn projection<W>(names: W) -> RowProjection<NodeService, W> {
    RowProjection {
        nodes: NodeService,
        names,
    }
}

/// Select physical token traversal and pairing together.
pub(crate) fn layout_facts<I, W>(names: W, instruments: I) -> Layout<I, W>
where
    I: Instruments,
    W: ModelNames,
{
    domain::layout_facts::service::LayoutFactsService::new(
        NodeService,
        domain::token_links::service::TokenLinksService::new(
            projection(names),
            instruments.clone(),
        ),
        instruments,
    )
}

/// Select the layout scanner used for named indentation rows.
pub(crate) fn indent_region<I, W>(names: W, instruments: I) -> Indentation<I, W>
where
    I: Instruments,
    W: ModelNames,
{
    domain::indent_region::service::IndentRegionService::new(
        layout_facts(names, instruments.clone()),
        NodeService,
        ryo_language::CellsService,
        instruments,
    )
}

/// Bind decoded percent-format projection and grammar flags.
pub(crate) fn format_syntax<I, W>(
    names: W,
    instruments: I,
) -> domain::format_syntax::service::FormatSyntaxService<I, NodeService, W>
where
    I: Instruments,
    W: ModelNames,
{
    domain::format_syntax::service::FormatSyntaxService::new(projection(names), instruments)
}

/// Bind the literal expression projection.
pub(crate) fn literal_expression_parsing<I, W>(
    names: W,
    instruments: I,
) -> domain::literal_expression_parsing::service::LiteralExpressionParsingService<I, NodeService, W>
where
    I: Instruments,
    W: ModelNames,
{
    domain::literal_expression_parsing::service::LiteralExpressionParsingService::new(
        projection(names),
        instruments,
    )
}

/// Bind annotation classification and projection.
pub(crate) fn semantic_syntax<I, W>(
    names: W,
    instruments: I,
) -> domain::semantic_syntax::service::SemanticSyntaxService<I, NodeService, W>
where
    I: Instruments,
    W: ModelNames,
{
    domain::semantic_syntax::service::SemanticSyntaxService::new(projection(names), instruments)
}

/// Bind name facts to the provider kit.
pub(crate) fn name_facts<I>(instruments: I) -> <PythonSemantics as SemanticProvider<I>>::NameFacts
where
    I: Instruments,
{
    NameFactsService::new(NodeService, instruments)
}

/// Bind standard library to the provider kit.
pub(crate) fn standard<I>(
    instruments: I,
) -> <PythonSemantics as SemanticProvider<I>>::StandardLibrary
where
    I: Instruments,
{
    StandardLibraryService::new(NodeService, name_facts(instruments.clone()), instruments)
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
    type Names = Names<I>;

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
    type Passes = Passes<I, Names<I>>;
}

/// Selected dictionary terms for unresolved imports and expressions.
type Unresolved<I> = UnresolvedNamesService<ryo_language::TermsService, I>;
/// Selected name and lexical policies.
type Names<I> = ModelNamesService<domain::qualification::types::BuiltinInventory, Unresolved<I>, I>;

/// Lexical pass and scope reader for this provider.
type Lexical<I, N> = ModelLexicalService<I, N>;

/// Select the Python reasons for unresolved names.
pub(crate) fn unresolved<I>(kit: &I) -> Unresolved<I>
where
    I: Instruments,
{
    UnresolvedNamesService::new(ryo_language::TermsService, kit.clone())
}

/// Use the same builtin inventory as the lexical projections.
pub(crate) fn model_names<I>(kit: &I) -> Names<I>
where
    I: Instruments,
{
    ModelNamesService::new(
        domain::qualification::types::BuiltinInventory,
        unresolved(kit),
        kit.clone(),
    )
}

/// Semantic stages sharing one selected name policy.
type Passes<I, N> = ModelPasses<
    Lexical<I, N>,
    <Declarations<I, N> as ModelDeclarations>::Builder,
    Definitions<I, N>,
    <Resolution<I, N> as ModelResolution>::Builder,
    ModelScheduleService<I, Lexical<I, N>, Definitions<I, N>>,
    ModelFlowService<
        I,
        Lexical<I, N>,
        Definitions<I, N>,
        Declarations<I, N>,
        ModelFramesService<I>,
        ModelReachingService<
            I,
            Lexical<I, N>,
            Definitions<I, N>,
            Declarations<I, N>,
            ModelFramesService<I>,
            N,
        >,
    >,
    N,
    Definitions<I, N>,
>;
/// Build the default lexical reader for focused model tests.
#[cfg(test)]
pub(crate) fn lexical_reader<I>(kit: &I) -> Lexical<I, Names<I>>
where
    I: Instruments,
{
    selected_lexical(model_names(kit), kit)
}
/// Use the linked catalog's vocabulary for declaration tests.
#[cfg(test)]
pub(crate) fn declarations<I>(kit: &I) -> Declarations<I, Names<I>>
where
    I: Instruments,
{
    selected_declarations(model_names(kit), kit)
}
/// Use the linked catalog's vocabulary for definition tests.
#[cfg(test)]
pub(crate) fn definitions<I>(kit: &I) -> Definitions<I, Names<I>>
where
    I: Instruments,
{
    selected_definitions(model_names(kit), kit)
}
/// Bind file interning before traversing any syntax.
pub(crate) fn selected_lexical<I, N>(names: N, kit: &I) -> Lexical<I, N>
where
    I: Instruments,
    N: ModelNames + Clone,
{
    ModelLexicalService::new(names, kit.clone())
}
/// Shared semantic policies chosen once for every model consumer.
type Declarations<I, N> = ModelDeclarationsService<Lexical<I, N>, I>;

/// Definition index and nonlocal routing policy.
type Definitions<I, N> = ModelDefinitionsService<Lexical<I, N>, Declarations<I, N>, N, I>;

/// Resolution policy for model and row lookups.
type Resolution<I, N> =
    ModelResolutionService<Lexical<I, N>, Declarations<I, N>, Definitions<I, N>, N, I>;

/// Bind scope redirects to lexical traversal.
pub(crate) fn selected_declarations<I, N>(names: N, kit: &I) -> Declarations<I, N>
where
    I: Instruments,
    N: ModelNames + Clone,
{
    ModelDeclarationsService::new(selected_lexical(names, kit), kit.clone())
}

/// Bind the definition index to the shared scoping rules.
pub(crate) fn selected_definitions<I, N>(names: N, kit: &I) -> Definitions<I, N>
where
    I: Instruments,
    N: ModelNames + Clone,
{
    ModelDefinitionsService::new(
        selected_lexical(names.clone(), kit),
        selected_declarations(names.clone(), kit),
        names,
        kit.clone(),
    )
}

/// Use the same scope and definition rules for every resolution request.
pub(crate) fn resolution<I, N>(names: N, kit: &I) -> Resolution<I, N>
where
    I: Instruments,
    N: ModelNames + Clone,
{
    ModelResolutionService::new(
        selected_lexical(names.clone(), kit),
        selected_declarations(names.clone(), kit),
        selected_definitions(names.clone(), kit),
        names,
        kit.clone(),
    )
}

/// Build a model with the default vocabulary for test fixtures.
#[cfg(test)]
pub(crate) fn model_builder<I>(instruments: I) -> <PythonSemantics as SemanticProvider<I>>::Builder
where
    I: Instruments,
{
    selected_model(model_names(&instruments), instruments)
}
/// Share one vocabulary across keyed readers, annotations and whole-file facts.
pub(crate) fn selected_model<I, N>(names: N, instruments: I) -> ModelViewService<Passes<I, N>, I>
where
    I: Instruments,
    N: ModelNames + Clone,
{
    ModelViewService::new(selected_passes(names, &instruments), instruments)
}
/// Selected passes for the linked catalog's substitution tests.
#[cfg(test)]
pub(crate) fn model_passes<I>(instruments: &I) -> <PythonSemantics as SemanticProvider<I>>::Passes
where
    I: Instruments,
{
    selected_passes(model_names(instruments), instruments)
}
/// Select all semantic passes together.
fn selected_passes<I, N>(names: N, instruments: &I) -> Passes<I, N>
where
    I: Instruments,
    N: ModelNames + Clone,
{
    let resolution = resolution(names.clone(), instruments);
    let lexical = selected_lexical(names.clone(), instruments);
    let declarations = selected_declarations(names.clone(), instruments);
    let definitions = selected_definitions(names.clone(), instruments);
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

use crate::outbound;
use crate::outbound::format_syntax::factory::ruff_literal_cformat;
use crate::outbound::literal_expression::factory::ruff_string_annotation;
use domain::spec_facts::service::SpecFactsService;
use std::sync::Arc;
/// Bind payload decoding and projection to the selected worker.
pub(crate) fn literal_facts<I>(
    instruments: I,
) -> <PythonSemantics as SemanticProvider<I>>::LiteralFacts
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
pub(crate) type FormatSpec<I, W> = domain::standard_format_spec::service::StandardFormatSpecService<
    I,
    NodeService,
    SpecFactsService<I, NodeService>,
    <PythonSemantics as SemanticProvider<I>>::LiteralFacts,
    W,
    <PythonSemantics as SemanticProvider<I>>::Unresolved,
>;

/// Select the grammar projection for brace and interpolated strings.
pub(crate) fn format_spec<I, W>(names: W, instruments: I) -> FormatSpec<I, W>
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

use crate::inbound::use_cases::walk::readers::{
    FormatReaders, brace_format::composition::BraceFormatReader, format::composition::FormatReader,
    format_specification::composition::FormatSpecificationReader,
    literal_expression::composition::LiteralExpressionReader,
    raw_format::composition::RawFormatReader,
};
/// Literal decoding shared by every string reader.
pub(crate) type Literals<I> = <PythonSemantics as SemanticProvider<I>>::LiteralFacts;
/// The selected percent-format projection.
pub(crate) type Percent<I, W> =
    domain::format_syntax::service::FormatSyntaxService<I, NodeService, W>;
/// Token grammar shared by literal and raw-format readers.
pub(crate) type RawGrammar<I, W> =
    domain::raw_format::service::RawFormatService<I, NodeService, W, Percent<I, W>>;
/// Decoded brace strings shared with the format specification writer.
pub(crate) type Braces<I, B, W> = BraceFormatReader<B, Literals<I>, NodeService, W>;

/// Annotation grammar answers projected into literal rows.
pub(crate) type LiteralWriter<I, W> =
    domain::literal_expression_parsing::service::LiteralExpressionParsingService<I, NodeService, W>;
/// Complete set of bound string readers.
type Formats<I, W, B, F, L> = FormatReaders<
    Braces<I, B, W>,
    FormatReader<F, Percent<I, W>, Literals<I>, NodeService>,
    LiteralExpressionReader<L, LiteralWriter<I, W>, Literals<I>, NodeService, RawGrammar<I, W>>,
    RawFormatReader<F, Literals<I>, NodeService, W, RawGrammar<I, W>>,
    FormatSpecificationReader<Braces<I, B, W>, FormatSpec<I, W>>,
>;

/// Bind each grammar once and share it with all consumers.
pub(crate) fn format_readers<I, W, B>(
    names: W,
    instruments: I,
    literals: Arc<Literals<I>>,
    brace: B,
) -> Formats<
    I,
    W,
    B,
    impl outbound::format_syntax::interface::FormatSyntaxPort,
    impl outbound::literal_expression::interface::LiteralExpressionPort,
>
where
    I: Instruments,
    W: ModelNames + Clone + Send + Sync + 'static,
    B: outbound::brace_format::interface::BraceFormatPort,
{
    let percent = format_syntax(names.clone(), instruments.clone());
    let braces = Arc::new(BraceFormatReader::new(
        NodeService,
        names.clone(),
        Arc::clone(&literals),
        brace,
    ));
    let grammar = Arc::new(domain::raw_format::service::RawFormatService::new(
        NodeService,
        names.clone(),
        percent.clone(),
        instruments.clone(),
    ));
    let syntax = Arc::new(ruff_literal_cformat(percent.clone(), instruments.clone()));
    FormatReaders {
        format_spec: FormatSpecificationReader::new(
            format_spec(names.clone(), instruments.clone()),
            Arc::clone(&braces),
        ),
        brace_format: braces,
        raw_format: RawFormatReader::new(
            Arc::clone(&grammar),
            NodeService,
            names.clone(),
            Arc::clone(&literals),
            Arc::clone(&syntax),
        ),
        percent: FormatReader::new(NodeService, Arc::clone(&literals), syntax, percent),
        literal_expression: LiteralExpressionReader::new(
            NodeService,
            literals,
            ruff_string_annotation(instruments.clone()),
            literal_expression_parsing(names, instruments),
            grammar,
        ),
    }
}
