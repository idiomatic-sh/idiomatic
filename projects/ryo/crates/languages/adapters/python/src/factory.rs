//! Link or register this provider with caller-supplied dependencies.

use crate::domain::binding_facts::interface::BindingFacts as _;
use crate::domain::lexical_facts::interface::LexicalFacts as _;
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
use crate::domain::relations::collections::relations::annotates::item::AnnotatesItem;
use crate::domain::relations::collections::relations::assigns::item::AssignsItem;
use crate::domain::relations::collections::relations::bytes_literal::item::BytesLiteralItem;
use crate::domain::relations::collections::relations::call_argument::item::CallArgumentItem;
use crate::domain::relations::collections::relations::comment::item::CommentItem;
use crate::domain::relations::collections::relations::decorates::item::DecoratesItem;
use crate::domain::relations::collections::relations::identifier::item::IdentifierItem;
use crate::domain::relations::collections::relations::interpolated_string_literal::item::InterpolatedStringLiteralItem;
use crate::domain::relations::collections::relations::literal_properties::item::LiteralPropertiesItem;
use crate::domain::relations::collections::relations::numeric_literal::item::NumericLiteralItem;
use crate::domain::relations::collections::relations::parameter::item::ParameterItem;
use crate::domain::relations::collections::relations::standard_library_import::item::StandardLibraryImportItem;
use crate::domain::relations::collections::relations::static_call::item::StaticCallItem;
use crate::domain::relations::collections::relations::static_import::item::StaticImportItem;
use crate::domain::relations::collections::relations::string_literal::item::StringLiteralItem;
use crate::domain::standard_library::service::StandardImportWriter;

use crate::types::{PythonSemantics, SemanticProvider};

use crate::domain::links::{interface::Links as _, service::LinksService};
use crate::domain::model_view::types::ProviderWalk;
use crate::domain::packages::types::MetadataDemand;
use crate::domain::relations::collections::relations::annotation_evaluation::item::AnnotationEvaluationItem;
use crate::domain::relations::collections::relations::binding_event::item::BindingEventItem;
use crate::domain::relations::collections::relations::binding_read::item::BindingReadItem;
use crate::domain::relations::collections::relations::binding_resolution::item::BindingResolutionItem;
use crate::domain::relations::collections::relations::binding_shadow::item::BindingShadowItem;
use crate::domain::relations::collections::relations::binding_use::item::BindingUseItem;
use crate::domain::relations::collections::relations::compiler_feature::item::CompilerFeatureItem;
use crate::domain::relations::collections::relations::constant_key::item::ConstantKeyItem;
use crate::domain::relations::collections::relations::defines::item::DefinesItem;
use crate::domain::relations::collections::relations::embedded_expression::item::EmbeddedExpressionItem;
use crate::domain::relations::collections::relations::expression_shape::item::ExpressionShapeItem;
use crate::domain::relations::collections::relations::expression_type::item::ExpressionTypeItem;
use crate::domain::relations::collections::relations::function::item::FunctionItem;
use crate::domain::relations::collections::relations::function_terminal::item::FunctionTerminalItem;
use crate::domain::relations::collections::relations::implicit_symbol::item::ImplicitSymbolItem;
use crate::domain::relations::collections::relations::inherits::item::InheritsItem;
use crate::domain::relations::collections::relations::language_target::item::LanguageTargetItem;
use crate::domain::relations::collections::relations::lookup_scope::item::LookupScopeItem;
use crate::domain::relations::collections::relations::qualified_name::item::QualifiedNameItem;
use crate::domain::relations::collections::relations::reference::item::ReferenceItem;
use crate::domain::relations::collections::relations::resolves::item::ResolvesItem;
use crate::domain::relations::collections::relations::scope::item::ScopeItem;
use crate::domain::relations::collections::relations::syntax_error::item::SyntaxErrorItem;
use crate::inbound::use_cases::project::service::{ProjectPorts, ReaderFactory};
use crate::inbound::use_cases::project::use_case::ProjectContract;
use crate::inbound::use_cases::walk::readers::source_location::composition::SourceLocationItem;
use crate::inbound::use_cases::walk::readers::token_link::composition::TokenLinkItem;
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
        build_worker(
            instruments.clone(),
            language(instruments.clone()),
            nodes(),
            settings,
        )
    }
}

/// Assemble relation readers for an indexed file.
pub(crate) fn direct_walk<I>(
    instruments: I,
    nodes: <PythonSemantics as SemanticProvider<I>>::Nodes,
) -> crate::types::PythonWalk<I>
where
    I: Instruments,
{
    let literals = LiteralWriter::new(nodes, instruments.clone());
    crate::types::PythonWalk {
        nodes,
        binding_event: BindingEventItem::new(instruments.clone()),
        binding_resolution: BindingResolutionItem::new(instruments.clone()),
        binding_use: BindingUseItem::new(instruments.clone()),
        annotation_evaluation: AnnotationEvaluationItem::new(instruments.clone()),
        compiler_feature: CompilerFeatureItem::new(instruments.clone()),
        defines: DefinesItem::new(instruments.clone()),
        embedded_expression: EmbeddedExpressionItem::new(instruments.clone()),
        function_terminal: FunctionTerminalItem::new(instruments.clone()),
        implicit_symbol: ImplicitSymbolItem::new(instruments.clone()),
        language_target: LanguageTargetItem::new(instruments.clone()),
        qualified_name: QualifiedNameItem::new(instruments.clone()),
        source_location: SourceLocationItem::new(instruments.clone()),
        syntax_error: SyntaxErrorItem::new(instruments.clone()),
        binding_read: BindingReadItem::new(instruments.clone()),
        binding_shadow: BindingShadowItem::new(instruments.clone()),
        constant_key: ConstantKeyItem::new(instruments.clone()),
        expression_shape: ExpressionShapeItem::new(instruments.clone()),
        expression_type: ExpressionTypeItem::new(instruments.clone()),
        function: FunctionItem::new(instruments.clone()),
        inherits: InheritsItem::new(instruments.clone()),
        lookup_scope: LookupScopeItem::new(instruments.clone()),
        reference: ReferenceItem::new(instruments.clone()),
        resolves: ResolvesItem::new(instruments.clone()),
        scope: ScopeItem::new(instruments.clone()),
        token_link: TokenLinkItem::new(instruments.clone()),
        annotates: AnnotatesItem::new(instruments.clone(), nodes),
        assigns: AssignsItem::new(instruments.clone(), nodes),
        static_call: StaticCallItem::new(instruments.clone(), nodes),
        bytes_literal: BytesLiteralItem::new(instruments.clone(), literals.clone()),
        call_argument: CallArgumentItem::new(
            instruments.clone(),
            CallArgumentWriter::new(nodes, instruments.clone()),
        ),
        comment: CommentItem::new(instruments.clone(), nodes),
        decorates: DecoratesItem::new(
            instruments.clone(),
            nodes,
            CallArgumentWriter::new(nodes, instruments.clone()),
        ),
        identifier: IdentifierItem::new(instruments.clone(), nodes),
        interpolated_string_literal: InterpolatedStringLiteralItem::new(
            instruments.clone(),
            literals.clone(),
        ),
        literal_properties: LiteralPropertiesItem::new(instruments.clone(), literals.clone()),
        numeric_literal: NumericLiteralItem::new(
            instruments.clone(),
            NumericLiteralWriter::new(nodes, instruments.clone()),
        ),
        parameter: ParameterItem::new(
            instruments.clone(),
            nodes,
            CallArgumentWriter::new(nodes, instruments.clone()),
        ),
        standard_library_import: StandardLibraryImportItem::new(
            instruments.clone(),
            StandardImportWriter::new(
                nodes,
                instruments.clone(),
                CallArgumentWriter::new(nodes, instruments.clone()),
            ),
        ),
        static_import: StaticImportItem::new(
            instruments.clone(),
            nodes,
            CallArgumentWriter::new(nodes, instruments.clone()),
        ),
        string_literal: StringLiteralItem::new(instruments.clone(), literals.clone()),
        literals,
        instruments,
    }
}

/// Bind the syntax worker and its semantic passes for both entry points.
pub(crate) fn build_worker<I, A>(
    instruments: I,
    language: A,
    nodes: <PythonSemantics as SemanticProvider<I>>::Nodes,
    settings: crate::settings::Settings,
) -> ProviderWalk<
    WalkPorts<
        impl crate::outbound::syntax::interface::SyntaxOutboundPort<I>,
        impl crate::outbound::notes::interface::NotesPort,
        I,
        impl crate::outbound::brace_format::interface::BraceFormatPort,
        impl crate::outbound::format_syntax::interface::FormatSyntaxPort,
        impl crate::outbound::literal_expression::interface::LiteralExpressionPort,
        A,
        impl crate::domain::fact_notes::interface::FactNotesServicePort,
    >,
>
where
    I: Instruments,
    A: ryo_language::walk::interface::LanguageServicePort + Send + Sync + 'static,
{
    let builder = model_builder(instruments.clone());
    ProviderWalk {
        ports: WalkPorts {
            fstrings: crate::domain::standard_format_spec::service::FStringWriter::new(
                nodes,
                crate::domain::spec_facts::service::SpecFactsService::new(
                    nodes,
                    instruments.clone(),
                ),
                instruments.clone(),
            ),
            direct: direct_walk(instruments.clone(), nodes),
            bindings: crate::domain::binding_facts::service::BindingFactsService
                .writer(instruments.clone()),
            keyed: crate::domain::keyed_rows::service::KeyedRowsService::new(
                nodes,
                instruments.clone(),
            ),
            lexical: crate::domain::lexical_facts::service::LexicalFactsService
                .writer(instruments.clone()),
            evaluations:
                crate::domain::annotation_evaluation::service::AnnotationEvaluationService::new(
                    nodes,
                    instruments.clone(),
                ),
            terminals: crate::domain::terminal_facts::service::TerminalFactsService::new(
                nodes,
                instruments.clone(),
            ),
            shapes: crate::domain::shape_facts::service::ShapeFactsService::new(
                nodes,
                instruments.clone(),
            ),
            keys: crate::domain::key_facts::service::KeyFactsService::new(
                nodes,
                instruments.clone(),
            ),
            renderer: crate::domain::rendering::service::RenderingService::new(instruments.clone()),
            types: crate::domain::type_facts::service::TypeFactsService::new(
                nodes,
                instruments.clone(),
            ),
            layout: crate::domain::layout_facts::service::LayoutFactsService::new(
                nodes,
                instruments.clone(),
            ),
            indentation: crate::domain::indent_region::service::IndentRegionService::new(
                nodes,
                crate::domain::layout_facts::service::LayoutFactsService::new(
                    nodes,
                    instruments.clone(),
                ),
                instruments.clone(),
            ),
            annotations: crate::domain::string_annotations::service::StringAnnotationsService::new(
                builder.clone(),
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
        },
    }
}

/// Bind project discovery, manifest readers and note decoding for both entry points.
pub(crate) fn build_project<I>(
    instruments: I,
    files: impl ryo_language::Files + Send + Sync + 'static,
) -> ProjectContract<
    impl ReaderFactory,
    impl crate::outbound::module_context::interface::ModuleContextPort,
    impl crate::outbound::notes::interface::NotesPort,
    I,
    impl ryo_language::Files + Send + Sync + 'static,
>
where
    I: Instruments,
{
    ProjectContract::new(ProjectPorts {
        manifests: crate::domain::manifests::service::ManifestsService::new(instruments.clone()),
        links: LinksService.resolver(instruments.clone()),
        namespace: crate::domain::project_namespace::service::ProjectNamespaceService::new(
            instruments.clone(),
        ),
        merging: crate::domain::merging::service::MergingService::new(instruments.clone()),
        files,
        readers: PythonReaderFactory {
            instruments: instruments.clone(),
        },
        module_context: filesystem(instruments.clone()),
        notes: postcard(instruments.clone()),
        instruments,
    })
}

impl<I: Instruments> SemanticProvider<I> for PythonSemantics {
    type BindingEvent = BindingEventItem<I>;
    type BindingResolution = BindingResolutionItem<I>;
    type BindingUse = BindingUseItem<I>;
    type AnnotationEvaluation = AnnotationEvaluationItem<I>;
    type CompilerFeature = CompilerFeatureItem<I>;
    type Defines = DefinesItem<I>;
    type EmbeddedExpression = EmbeddedExpressionItem<I>;
    type FunctionTerminal = FunctionTerminalItem<I>;
    type ImplicitSymbol = ImplicitSymbolItem<I>;
    type LanguageTarget = LanguageTargetItem<I>;
    type QualifiedName = QualifiedNameItem<I>;
    type SourceLocation = SourceLocationItem<I>;
    type SyntaxError = SyntaxErrorItem<I>;
    type BindingRead = BindingReadItem<I>;
    type BindingShadow = BindingShadowItem<I>;
    type ConstantKey = ConstantKeyItem<I>;
    type ExpressionShape = ExpressionShapeItem<I>;
    type ExpressionType = ExpressionTypeItem<I>;
    type Function = FunctionItem<I>;
    type Inherits = InheritsItem<I>;
    type LookupScope = LookupScopeItem<I>;
    type Reference = ReferenceItem<I>;
    type Resolves = ResolvesItem<I>;
    type Scope = ScopeItem<I>;
    type TokenLink = TokenLinkItem<I>;
    type Annotates = AnnotatesItem<I, Self::Nodes>;
    type Assigns = AssignsItem<I, Self::Nodes>;
    type StaticCall = StaticCallItem<I, Self::Nodes>;
    type BytesLiteral = BytesLiteralItem<I, Self::Literals>;
    type CallArgument = CallArgumentItem<I, CallArgumentWriter<I, Self::Nodes>>;
    type Comment = CommentItem<I, Self::Nodes>;
    type Decorates = DecoratesItem<I, Self::Nodes, CallArgumentWriter<I, Self::Nodes>>;
    type Identifier = IdentifierItem<I, Self::Nodes>;
    type InterpolatedStringLiteral = InterpolatedStringLiteralItem<I, Self::Literals>;
    type LiteralProperties = LiteralPropertiesItem<I, Self::Literals>;
    type NumericLiteral = NumericLiteralItem<I, NumericLiteralWriter<I, Self::Nodes>>;
    type Parameter = ParameterItem<I, Self::Nodes, CallArgumentWriter<I, Self::Nodes>>;
    type StandardLibraryImport = StandardLibraryImportItem<
        I,
        StandardImportWriter<I, Self::Nodes, CallArgumentWriter<I, Self::Nodes>>,
    >;
    type StaticImport = StaticImportItem<I, Self::Nodes, CallArgumentWriter<I, Self::Nodes>>;
    type StringLiteral = StringLiteralItem<I, Self::Literals>;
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
pub fn new<I, D, R>(
    instruments: I,
    dependencies: D,
    dictionaries: impl ryo_language::Dictionaries<Instruments = I>,
    registrar: &mut R,
    settings: crate::settings::Settings,
) -> Result<R::Registered, ryo_language::FixedNamesError>
where
    I: Instruments,
    D: ryo_language::Files + Send + Sync + 'static,
    R: ryo_language::LanguageRegistration<I>,
{
    let walk = build_walk(
        instruments.clone(),
        crate::domain::language::factory::new,
        || crate::domain::node::service::NodeService,
        settings,
    );
    let project = build_project(instruments.clone(), dependencies);
    ryo_language::link!(
        crate::domain::language::constants::NAME,
        walk: walk,
        project: project,
        manifests: crate::inbound::use_cases::project::use_case::PythonManifests,
        dictionaries: dictionaries,
        instruments: instruments,
        register: registrar,
    )
}
