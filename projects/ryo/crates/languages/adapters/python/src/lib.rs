#![cfg_attr(doc, doc = include_str!("../README.md"))]
#![cfg_attr(not(doc), doc = env!("CARGO_PKG_DESCRIPTION"))]

pub(crate) mod inbound;
pub(crate) mod outbound;

mod domain;
pub mod settings;
mod types;

use domain::annotation_evaluation::service::AnnotationEvaluationService;
use domain::binding_facts::interface::BindingFacts;
use domain::expression_shapes::service::ExpressionShapesService;
use domain::expression_types::service::ExpressionTypesService;
use domain::keyed_rows::interface::KeyedRows;
use domain::layout_facts::service::LayoutFactsService;
use domain::lexical_facts::interface::LexicalFacts;
use domain::lookup_path::interface::LookupPath;
use domain::model::service::ModelService;
use domain::model_declarations::interface::ModelDeclarations;
use domain::model_declarations::service::ModelDeclarationsService;
use domain::model_declarations::types::DeclarationsBuilder;
use domain::model_definitions::interface::ModelDefinitions;
use domain::model_definitions::service::ModelDefinitionsService;
use domain::model_definitions::types::DefinitionsBuilder;
use domain::model_flow::service::ModelFlowService;
use domain::model_frames::service::ModelFramesService;
use domain::model_lexical::interface::ModelLexical;
use domain::model_lexical::service::ModelLexicalService;
use domain::model_lexical::types::LexicalBuilder;
use domain::model_names::interface::ModelNames;
use domain::model_names::service::ModelNamesService;
use domain::model_reaching::service::ModelReachingService;
use domain::model_resolution::interface::ModelResolution;
use domain::model_resolution::service::ModelResolutionService;
use domain::model_resolution::types::ResolutionBuilder;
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
use domain::unresolved_names::interface::UnresolvedNames as _;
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
use crate::domain::packages::types::MetadataDemand;
use crate::inbound::use_cases::project::service::{ProjectPorts, ReaderFactory};
use crate::inbound::use_cases::project::use_case::ProjectContract;
use crate::inbound::use_cases::walk::use_case::{WalkNotes, WalkPorts};
use crate::outbound::brace_format::factory::ruff_literal_braceformat;
use crate::outbound::format_syntax::factory::ruff_literal_cformat;
use crate::outbound::literal_expression::factory::ruff_string_annotation;
use crate::outbound::manifest_reading::factory::{pep621, pip, pipenv, poetry, uv};
use crate::outbound::manifest_reading::interface::ManifestReadingPort as _;
use crate::outbound::manifest_reading::types::{AvailableManifests, Claim, ManifestRead};
use crate::outbound::module_context::factory::filesystem;
use crate::outbound::notes::factory::postcard;
use crate::outbound::syntax::factory::ruff_python_parser;
use crate::settings::parser_settings::value::PythonParserSettings;
use domain::links::{interface::Links as _, service::LinksService};
use ryo_language::{
    FixedNamesError, Instruments, LanguageConnection, LanguageRegistration, ManifestFile,
    ManifestName,
};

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
        labels: names.batch(instruments.clone()),
        builtins: domain::qualification::types::BuiltinWriter {
            qualification: domain::qualification::service::QualificationService,
            names: names.clone(),
            instruments: instruments.clone(),
        },
        origins: UnresolvedNamesService.origins(instruments.clone()),
    };
    domain::lexical_facts::service::LexicalFactsService::new(
        ModelLexicalService,
        names,
        ModelResolutionService,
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
        ModelLexicalService,
        ModelDeclarationsService,
        ModelDefinitionsService,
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
        ModelLexicalService,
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
        names,
        NodeService,
        diagnostics,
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
        ModelNamesService,
        ryo_language::DecodedService,
        instruments,
    )
}

/// Select physical token traversal and pairing together.
fn layout_facts<I>(instruments: I) -> <PythonSemantics as SemanticProvider<I>>::Layout
where
    I: Instruments,
{
    LayoutFactsService::new(
        NodeService,
        domain::token_links::service::TokenLinksService::new(
            NodeService,
            ModelNamesService,
            instruments.clone(),
        ),
        instruments,
    )
}

/// Select the layout scanner used for named indentation rows.
fn indent_region<I>(instruments: I) -> <PythonSemantics as SemanticProvider<I>>::Indentation
where
    I: Instruments,
{
    domain::indent_region::service::IndentRegionService::new(
        layout_facts(instruments.clone()),
        NodeService,
        ryo_language::CellsService,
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
        ModelNamesService,
        UnresolvedNamesService,
        instruments,
    )
}

/// Select the grammar projection for brace and interpolated strings.
fn format_spec<I>(instruments: I) -> <PythonSemantics as SemanticProvider<I>>::FormatSpec
where
    I: Instruments,
{
    domain::standard_format_spec::service::StandardFormatSpecService::new(
        NodeService,
        SpecFactsService::new(NodeService, instruments.clone()),
        literal_facts(instruments.clone()),
        ModelNamesService,
        UnresolvedNamesService,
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
    ExpressionTypesService::new(NodeService, ModelNamesService, instruments)
}

/// Bind name facts to the provider kit.
fn name_facts<I>(instruments: I) -> <PythonSemantics as SemanticProvider<I>>::NameFacts
where
    I: Instruments,
{
    NameFactsService::new(NodeService, instruments)
}

/// Bind standard library to the provider kit.
fn standard<I>(instruments: I) -> <PythonSemantics as SemanticProvider<I>>::StandardLibrary
where
    I: Instruments,
{
    StandardLibraryService::new(NodeService, name_facts(instruments.clone()), instruments)
}

/// Bind the `format_syntax` projection to the provider recording kit.
fn format_syntax<I>(
    instruments: I,
) -> domain::format_syntax::service::FormatSyntaxService<I, NodeService, ModelNamesService>
where
    I: Instruments,
{
    domain::format_syntax::service::FormatSyntaxService::new(
        NodeService,
        ModelNamesService,
        instruments,
    )
}

/// Bind the `literal_expression_parsing` projection to the provider recording kit.
fn literal_expression_parsing<I>(
    instruments: I,
) -> domain::literal_expression_parsing::service::LiteralExpressionParsingService<
    I,
    NodeService,
    ModelNamesService,
>
where
    I: Instruments,
{
    domain::literal_expression_parsing::service::LiteralExpressionParsingService::new(
        NodeService,
        ModelNamesService,
        instruments,
    )
}

/// Bind the `semantic_syntax` projection to the provider recording kit.
fn semantic_syntax<I>(
    instruments: I,
) -> domain::semantic_syntax::service::SemanticSyntaxService<I, NodeService, ModelNamesService>
where
    I: Instruments,
{
    domain::semantic_syntax::service::SemanticSyntaxService::new(
        NodeService,
        ModelNamesService,
        instruments,
    )
}

/// Bind the `raw_format` projection to the provider recording kit.
fn raw_format<I>(
    instruments: I,
) -> domain::raw_format::service::RawFormatService<
    I,
    NodeService,
    ModelNamesService,
    domain::format_syntax::service::FormatSyntaxService<I, NodeService, ModelNamesService>,
>
where
    I: Instruments,
{
    domain::raw_format::service::RawFormatService::new(
        NodeService,
        ModelNamesService,
        format_syntax(instruments.clone()),
        instruments,
    )
}

/// Concrete worker graph selected for Python at the provider root.
type ProviderWalk<I, S, N, B, F, L, R, A> = PythonWalk<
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
        domain::raw_format::service::RawFormatService<
            I,
            NodeService,
            ModelNamesService,
            domain::format_syntax::service::FormatSyntaxService<I, NodeService, ModelNamesService>,
        >,
        domain::format_syntax::service::FormatSyntaxService<I, NodeService, ModelNamesService>,
        domain::literal_expression_parsing::service::LiteralExpressionParsingService<
            I,
            NodeService,
            ModelNamesService,
        >,
    >,
>;

/// Bind the syntax worker and its semantic passes for both entry points.
fn build_walk<I>(
    settings: PythonParserSettings,
    instruments: I,
    names: impl ModelNames + Clone + Send + Sync + 'static,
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
>
where
    I: Instruments,
{
    let builder = model_builder(instruments.clone());
    let lexical = lexical_facts(builder.clone(), names.clone(), instruments.clone());
    let readers = semantic_rows(
        builder.clone(),
        lexical.clone(),
        names,
        diagnostics,
        instruments.clone(),
    );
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
            names: ModelNamesService,
            unresolved: UnresolvedNamesService,
            lexical: ModelLexicalService,
            shape_rows: shape_rows(instruments.clone()),
            type_rows: type_rows(instruments.clone()),
            name_facts: name_facts(instruments.clone()),
            standard: standard(instruments.clone()),
            indexer: NodeService,
            identifiers: domain::node::types::IdentifierWriter {
                nodes: NodeService,
                instruments: instruments.clone(),
            },
            format_spec: format_spec(instruments.clone()),
            numbers: numeric_literals(instruments.clone()),
            literals: literal_facts(instruments.clone()),
            evaluations: AnnotationEvaluationService::new(NodeService, instruments.clone()),
            terminals: domain::terminal_facts::service::TerminalFactsService::new(
                NodeService,
                ModelNamesService,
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
            layout: layout_facts(instruments.clone()),
            indentation: indent_region(instruments.clone()),
            annotations: domain::string_annotations::service::StringAnnotationsService::new(
                builder.clone(),
                lexical,
                ModelLexicalService,
                semantic_syntax(instruments.clone()),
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
            raw_format: raw_format(instruments.clone()),
            percent: format_syntax(instruments.clone()),
            literal_writer: literal_expression_parsing(instruments.clone()),
            embedded: semantic_syntax(instruments.clone()),
            format_syntax: ruff_literal_cformat(
                format_syntax(instruments.clone()),
                instruments.clone(),
            ),
            literal_expression: ruff_string_annotation(instruments),
        },
    }
}

/// Bind project discovery, manifest readers and note decoding for both entry points.
fn build_project<I>(
    instruments: I,
) -> ProjectContract<
    impl ReaderFactory,
    impl outbound::module_context::interface::ModuleContextPort,
    impl outbound::notes::interface::NotesPort,
    I,
>
where
    I: Instruments,
{
    ProjectContract::new(ProjectPorts {
        manifests: domain::manifests::service::ManifestsService::new(instruments.clone()),
        links: LinksService.resolver(instruments.clone()),
        namespace: domain::project_namespace::service::ProjectNamespaceService::new(
            instruments.clone(),
        ),
        merging: domain::merging::service::MergingService::new(instruments.clone()),
        language: language(instruments.clone()),
        readers: PythonReaderFactory {
            instruments: instruments.clone(),
        },
        module_context: filesystem(instruments.clone()),
        notes: postcard(instruments.clone()),
        instruments,
    })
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
        ModelNamesService,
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
        ModelNamesService,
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
    type Embedded =
        domain::semantic_syntax::service::SemanticSyntaxService<I, NodeService, ModelNamesService>;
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
        ModelNamesService,
        TerminalFlowService<I>,
    >;
    type Nodes = NodeService;
    type Children = domain::node_categories::service::NodeCategoriesService<I>;
    type Names = ModelNamesService;
    type Unresolved = UnresolvedNamesService;
    type Lexical = ModelLexicalService;
    type ExpressionShapes = ExpressionShapesService<I, NodeService>;
    type ExpressionTypes = ExpressionTypesService<I, NodeService, ModelNamesService>;
    type NameFacts = NameFactsService<I, NodeService>;
    type StandardLibrary = StandardLibraryService<I, NodeService, Self::NameFacts>;
    type Indexer = NodeService;
    type Identifiers = <NodeService as domain::node::interface::Node>::Writer<I>;
    type Layout = LayoutFactsService<
        I,
        NodeService,
        domain::token_links::service::TokenLinksService<I, NodeService, ModelNamesService>,
    >;
    type Indentation = domain::indent_region::service::IndentRegionService<
        I,
        Self::Layout,
        NodeService,
        ryo_language::CellsService,
    >;
    type FormatSpec = domain::standard_format_spec::service::StandardFormatSpecService<
        I,
        NodeService,
        SpecFactsService<I, NodeService>,
        Self::LiteralFacts,
        ModelNamesService,
        UnresolvedNamesService,
    >;
    type Language = domain::language::service::LanguageService<I, ryo_language::FilesService<I>>;
    type Numbers =
        NumericLiteralsService<I, NodeService, ModelNamesService, ryo_language::DecodedService>;
    type LiteralFacts = domain::literal_facts::service::LiteralFactsService<
        I,
        NodeService,
        ModelNamesService,
        UnresolvedNamesService,
    >;
    type Builder = ModelViewService<Self::Passes, I>;
    type Passes = ModelPasses<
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
    ModelPasses {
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
    }
}
