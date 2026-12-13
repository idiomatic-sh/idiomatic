#![cfg_attr(doc, doc = include_str!("../README.md"))]
#![cfg_attr(not(doc), doc = env!("CARGO_PKG_DESCRIPTION"))]

pub(crate) mod inbound;
pub(crate) mod outbound;

mod composition;
mod domain;
pub mod settings;
mod types;

use crate::domain::language::constants::PYTHON_MANIFESTS;
use crate::domain::packages::types::MetadataDemand;
use crate::inbound::use_cases::project::service::{
    ManifestReading, ManifestReadingService, ProjectPorts, ReaderFactory,
};
use crate::inbound::use_cases::project::use_case::ProjectContract;
use crate::outbound::manifest_reading::factory::{pep621, pip, pipenv, poetry, uv};
use crate::outbound::manifest_reading::interface::ManifestReadingPort as _;
use crate::outbound::manifest_reading::types::{
    AvailableManifests, Claim, ManifestPolicies, ManifestRead,
};
use composition::{
    format_syntax, indent_region, layout_facts, literal_expression_parsing, literal_facts,
    model_names, name_facts, resolution, selected_declarations, selected_definitions,
    selected_lexical, selected_model, semantic_syntax, shape_rows, standard, type_rows, unresolved,
};
use domain::annotation_evaluation::service::AnnotationEvaluationService;
use domain::binding_facts::interface::BindingFacts;
use domain::keyed_rows::interface::KeyedRows;
use domain::labels::service::LabelsService;
use domain::lexical_facts::interface::LexicalFacts;
use domain::links::service::LinksService;
use domain::lookup_path::interface::LookupPath;
use domain::model::service::ModelService;
use domain::model_names::interface::ModelNames;
use domain::node::service::NodeService;
use domain::numeric_literals::service::NumericLiteralsService;
use domain::string_annotations::interface::StringAnnotations;
use domain::terminal_flow::service::TerminalFlowService;
use domain::type_facts::service::TypeFactsService;
use ryo_language::{ManifestFile, ManifestName};
pub use types::PythonPoint;
use types::{PythonSemantics, SemanticProvider};

#[cfg(test)]
pub(crate) mod cases;

#[cfg(test)]
pub(crate) mod fixtures;

#[cfg(test)]
mod lib_test;
#[cfg(test)]
use composition::{declarations, definitions, lexical_reader, model_builder, model_passes};

use crate::domain::fact_notes::service::FactNotesService;
use crate::domain::model_view::types::PythonWalk;
use crate::inbound::use_cases::walk::use_case::{WalkNotes, WalkPorts};
use crate::outbound::brace_format::factory::ruff_literal_braceformat;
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
        selected_lexical(names.clone(), &instruments),
        names.clone(),
        resolution(names, &instruments),
        python_nodes(),
        ryo_language::CellsService,
        ports,
        instruments,
    )
}

/// Select the namespace traversal for whole and keyed lookup rows.
fn lookup_paths<I>(
    facts: impl LexicalFacts + Send + Sync,
    names: impl ModelNames + Clone + Send + Sync,
    instruments: I,
) -> impl LookupPath + Send + Sync
where
    I: Instruments,
{
    domain::lookup_path::service::LookupPathService::new(
        facts,
        names.clone(),
        selected_lexical(names.clone(), &instruments),
        selected_declarations(names.clone(), &instruments),
        selected_definitions(names, &instruments),
        instruments,
    )
}

/// Use the same lexical and lookup policies for all flow facts.
fn binding_facts<I>(
    view: impl domain::model_view::interface::ReadModel + Clone + Send + Sync,
    facts: impl LexicalFacts + Send + Sync,
    paths: impl LookupPath + Send + Sync,
    names: impl ModelNames + Clone + Send + Sync,
    instruments: I,
) -> impl BindingFacts + Send + Sync
where
    I: Instruments,
{
    domain::binding_facts::service::BindingFactsService::new(
        view,
        facts,
        names.clone(),
        selected_lexical(names, &instruments),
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
        python_nodes(),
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
        python_nodes(),
        ryo_language::KeysService,
        ModelService::new(),
        domain::model::types::KeyTablePreparer {
            model: ModelService::new(),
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
        python_nodes(),
        ryo_language::KeysService,
        ModelService::new(),
        domain::model::types::KeyTablePreparer {
            model: ModelService::new(),
            instruments: instruments.clone(),
        },
        LabelsService::new(),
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
        python_nodes(),
        model_names(&instruments),
        ryo_language::DecodedService,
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

/// Node projections selected for all Python readers.
type PythonNodes = NodeService<ryo_language::CellsService, LabelsService>;

/// Bind the same field numbering and file key codec for every reader.
const fn python_nodes() -> PythonNodes {
    NodeService::new(ryo_language::CellsService, LabelsService::new())
}

use crate::outbound::format_syntax::factory::ruff_literal_cformat;
use crate::outbound::literal_expression::factory::ruff_string_annotation;
use domain::spec_facts::service::SpecFactsService;
use inbound::use_cases::walk::service::WalkMetadataService;
use std::sync::Arc;

/// Formatting projection selected with the walk vocabulary.
type FormatSpec<I, W> = domain::standard_format_spec::service::StandardFormatSpecService<
    I,
    PythonNodes,
    SpecFactsService<I, PythonNodes>,
    <PythonSemantics as SemanticProvider<I>>::LiteralFacts,
    W,
    <PythonSemantics as SemanticProvider<I>>::Unresolved,
>;

/// Select the grammar projection for brace and interpolated strings.
fn format_spec<I, W>(names: W, instruments: I) -> FormatSpec<I, W>
where
    I: Instruments,
{
    domain::standard_format_spec::service::StandardFormatSpecService::new(
        python_nodes(),
        SpecFactsService::new(python_nodes(), instruments.clone()),
        literal_facts(instruments.clone()),
        names,
        unresolved(&instruments),
        instruments,
    )
}

use inbound::use_cases::walk::readers::{
    FormatReaders, brace_format::composition::BraceFormatReader, format::composition::FormatReader,
    format_specification::composition::FormatSpecificationReader,
    literal_expression::composition::LiteralExpressionReader,
    raw_format::composition::RawFormatReader,
};
/// Literal decoder for format fields and literal expressions. The spec writer binds its own decoder.
type Literals<I> = <PythonSemantics as SemanticProvider<I>>::LiteralFacts;
/// The selected percent-format projection.
type Percent<I, W> = domain::format_syntax::service::FormatSyntaxService<I, PythonNodes, W>;
/// Token grammar shared by literal and raw-format readers.
type RawGrammar<I, W> =
    domain::raw_format::service::RawFormatService<I, PythonNodes, W, Percent<I, W>>;
/// Decoded brace strings shared with the format specification writer.
type Braces<I, B, W> = BraceFormatReader<B, Literals<I>, PythonNodes, W>;

/// Annotation grammar answers projected into literal rows.
type LiteralWriter<I, W> =
    domain::literal_expression_parsing::service::LiteralExpressionParsingService<I, PythonNodes, W>;
/// Complete set of bound string readers.
type Formats<I, W, B, F, L> = FormatReaders<
    Braces<I, B, W>,
    FormatReader<F, Percent<I, W>, Literals<I>, PythonNodes>,
    LiteralExpressionReader<L, LiteralWriter<I, W>, Literals<I>, PythonNodes, RawGrammar<I, W>>,
    RawFormatReader<F, Literals<I>, PythonNodes, W, RawGrammar<I, W>>,
    FormatSpecificationReader<Braces<I, B, W>, FormatSpec<I, W>>,
>;

/// Select grammars here and clone the percent projection for the readers that use it.
fn format_readers<I, W, B>(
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
        python_nodes(),
        names.clone(),
        Arc::clone(&literals),
        brace,
    ));
    let grammar = Arc::new(domain::raw_format::service::RawFormatService::new(
        python_nodes(),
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
            python_nodes(),
            names.clone(),
            Arc::clone(&literals),
            Arc::clone(&syntax),
        ),
        percent: FormatReader::new(python_nodes(), Arc::clone(&literals), syntax, percent),
        literal_expression: LiteralExpressionReader::new(
            python_nodes(),
            literals,
            ruff_string_annotation(instruments.clone()),
            literal_expression_parsing(names, instruments),
            grammar,
        ),
    }
}

/// Ordered field vocabulary exposed at registration.
type FieldVocabulary<I> = <LabelsService as domain::labels::interface::Labels>::Vocabulary<I>;
/// Concrete worker graph selected for Python at the provider root.
type ProviderWalk<I, S, N, B, F, L, R, A, W, J> = PythonWalk<
    WalkPorts<
        S,
        WalkNotes<N, FactNotesService<I, PythonNodes>>,
        I,
        Braces<I, B, W>,
        FormatReader<F, Percent<I, W>, Literals<I>, PythonNodes>,
        LiteralExpressionReader<L, LiteralWriter<I, W>, Literals<I>, PythonNodes, RawGrammar<I, W>>,
        ryo_language::FillService<I, ryo_language::CatalogService, R>,
        A,
        RawFormatReader<F, Literals<I>, PythonNodes, W, RawGrammar<I, W>>,
        domain::rendering::service::RenderingService<I>,
        WalkMetadataService<I, FieldVocabulary<I>>,
        ModelService,
        FormatSpecificationReader<Braces<I, B, W>, FormatSpec<I, W>>,
        J,
    >,
>;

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
    let builder = selected_model(names.clone(), instruments.clone());
    let lexical = lexical_facts(builder.clone(), names.clone(), instruments.clone());
    let readers = semantic_rows(
        builder.clone(),
        lexical.clone(),
        names.clone(),
        diagnostics,
        instruments.clone(),
    );
    let literals = Arc::new(literal_facts(instruments.clone()));
    PythonWalk {
        ports: WalkPorts {
            fills: ryo_language::FillService::with_readers(
                ryo_language::CatalogService,
                instruments.clone(),
                readers,
            ),
            nodes: python_nodes(),
            children: domain::node_categories::service::NodeCategoriesService::new(
                instruments.clone(),
            ),
            unresolved: unresolved(&instruments),
            shape_rows: shape_rows(instruments.clone()),
            type_rows: type_rows(instruments.clone()),
            name_facts: name_facts(instruments.clone()),
            standard: standard(instruments.clone()),
            indexer: python_nodes(),
            identifiers: domain::node::types::IdentifierWriter {
                nodes: python_nodes(),
                instruments: instruments.clone(),
            },
            numbers: numeric_literals(instruments.clone()),
            literals: Arc::clone(&literals),
            evaluations: AnnotationEvaluationService::new(python_nodes(), instruments.clone()),
            terminals: domain::terminal_facts::service::TerminalFactsService::new(
                python_nodes(),
                model_names(&instruments),
                TerminalFlowService::new(instruments.clone()),
                instruments.clone(),
            ),
            shapes: shapes_pass(instruments.clone()),
            keys: keys_pass(instruments.clone()),
            renderer: domain::rendering::service::RenderingService::new(instruments.clone()),
            types: TypeFactsService::new(
                python_nodes(),
                literal_facts(instruments.clone()),
                type_rows(instruments.clone()),
                instruments.clone(),
            ),
            indentation: indent_region(names.clone(), instruments.clone()),
            annotations: domain::string_annotations::service::StringAnnotationsService::new(
                builder,
                lexical,
                selected_lexical(names.clone(), &instruments),
                semantic_syntax(names.clone(), instruments.clone()),
                instruments.clone(),
            ),
            language: language(instruments.clone()),
            settings,
            syntax: ruff_python_parser(
                settings,
                instruments.clone(),
                node_fields(instruments.clone()),
                python_nodes(),
            ),
            notes: WalkNotes {
                facts: FactNotesService::new(python_nodes(), instruments.clone()),
                codec: postcard(instruments.clone()),
            },
            instruments: instruments.clone(),
            metadata: WalkMetadataService::new(
                domain::labels::types::OrderedFields {
                    labels: LabelsService::new(),
                    instruments: instruments.clone(),
                },
                instruments.clone(),
            ),
            model: ModelService::new(),
            formats: format_readers(
                names,
                instruments.clone(),
                literals,
                ruff_literal_braceformat(instruments),
            ),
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

impl types::ManifestSymbols for PythonSemantics {
    type Table = ryo_language::SymbolTableService;
    const TABLE: Self::Table = ryo_language::SymbolTableService;
}

/// Register every manifest format against the same provider policies.
struct PythonReaderFactory<P>(P);

impl<
    I: Instruments,
    P: domain::packages::interface::Packages + Clone + Send + Sync,
    D: domain::dependencies::interface::RequirementSyntax + Clone + Send + Sync,
> ReaderFactory for PythonReaderFactory<ManifestPolicies<I, P, D>>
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
        let pep621_reader = pep621(self.0.clone());
        let uv_reader = uv(self.0.packages.clone(), self.0.instruments.clone());
        let poetry_reader = poetry(self.0.clone());
        let pip_reader = pip(
            self.0.packages.clone(),
            self.0.dependencies.clone(),
            self.0.instruments.clone(),
            AvailableManifests(available.to_vec()),
        );
        let pipenv_reader = pipenv(self.0.clone());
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

/// Shared workspace matcher for dependency overrides and membership rows.
type Patterns<I> = domain::patterns::service::PatternsService<I>;
/// The provider's package path and file indexing policies.
type Packages<I, W> = domain::packages::service::PackagesService<W, I>;
/// Dependencies bound to the same matcher and package policies.
type Dependencies<I, W> = domain::dependencies::service::DependenciesService<
    Packages<I, W>,
    <PythonSemantics as SemanticProvider<I>>::Unresolved,
    I,
>;
/// Project graph used for both registration paths and test substitutions.
type ProviderProject<R, C, N, I, W> = ProjectContract<
    R,
    C,
    N,
    I,
    domain::manifests::service::ManifestsService<I>,
    LinksService<Packages<I, W>, I>,
    domain::project_namespace::service::ProjectNamespaceService<I>,
    Dependencies<I, W>,
    Packages<I, W>,
    ryo_language::ProjectContextService,
>;
/// Select one grammar for all readers and link projections.
fn manifest_policies<I, W>(
    matcher: W,
    instruments: I,
) -> ManifestPolicies<I, Packages<I, W>, Dependencies<I, W>>
where
    I: Instruments,
    W: domain::patterns::interface::MatchWorkspaces + Clone,
{
    let packages = Packages::new(matcher, instruments.clone());
    let dependencies = Dependencies::new(
        packages.clone(),
        unresolved(&instruments),
        instruments.clone(),
    );
    ManifestPolicies {
        packages,
        dependencies,
        instruments,
    }
}
/// Default package grammar for focused adapter tests.
#[cfg(test)]
fn packages<I>(kit: &I) -> Packages<I, Patterns<I>>
where
    I: Instruments,
{
    manifest_policies(Patterns::new(kit.clone()), kit.clone()).packages
}
/// Default dependency grammar for focused adapter tests.
#[cfg(test)]
fn dependencies<I>(kit: &I) -> Dependencies<I, Patterns<I>>
where
    I: Instruments,
{
    manifest_policies(Patterns::new(kit.clone()), kit.clone()).dependencies
}
/// Compose demand, package and namespace operations with the selected external ports.
fn project_with<R, C, N, I, W>(
    policies: ManifestPolicies<I, Packages<I, W>, Dependencies<I, W>>,
    readers: R,
    module_context: C,
    notes: N,
) -> ProviderProject<impl ManifestReading, C, N, I, W>
where
    W: domain::patterns::interface::MatchWorkspaces + Clone + Send + Sync + 'static,
    R: ReaderFactory,
    C: outbound::module_context::interface::ModuleContextPort,
    N: outbound::notes::interface::NotesPort,
    I: Instruments,
{
    let reading = ManifestReadingService::new(
        readers,
        domain::merging::service::MergingService::new(
            policies.packages.clone(),
            policies.instruments.clone(),
        ),
        policies.instruments.clone(),
    );
    project_using(policies, reading, module_context, notes)
}
/// Wire one manifest service for both discovery and resolution.
fn project_using<R, C, N, I, W>(
    policies: ManifestPolicies<I, Packages<I, W>, Dependencies<I, W>>,
    reading: R,
    module_context: C,
    notes: N,
) -> ProviderProject<R, C, N, I, W>
where
    W: domain::patterns::interface::MatchWorkspaces + Clone + Send + Sync + 'static,
    R: ManifestReading,
    C: outbound::module_context::interface::ModuleContextPort,
    N: outbound::notes::interface::NotesPort,
    I: Instruments,
{
    let ManifestPolicies {
        packages,
        dependencies,
        instruments,
    } = policies;
    ProjectContract::new(ProjectPorts {
        manifests: domain::manifests::service::ManifestsService::new(instruments.clone()),
        links: LinksService::new(packages.clone(), instruments.clone()),
        namespace: domain::project_namespace::service::ProjectNamespaceService::new(
            instruments.clone(),
        ),
        reading,
        dependencies,
        packages,
        context: ryo_language::ProjectContextService,
        language: language(instruments.clone()),
        module_context,
        notes,
        instruments,
    })
}
/// Bind project discovery, manifest readers and note decoding for both entry points.
fn build_project<I>(
    instruments: I,
) -> ProviderProject<
    impl ManifestReading,
    impl outbound::module_context::interface::ModuleContextPort,
    impl outbound::notes::interface::NotesPort,
    I,
    Patterns<I>,
>
where
    I: Instruments,
{
    let policies = manifest_policies(Patterns::new(instruments.clone()), instruments.clone());
    project_with(
        policies.clone(),
        PythonReaderFactory(policies),
        filesystem(instruments.clone()),
        postcard(instruments),
    )
}

/// Share one ancestry policy across disk and host-supplied module context.
fn filesystem<I>(instruments: I) -> impl outbound::module_context::interface::ModuleContextPort
where
    I: Instruments,
{
    outbound::module_context::factory::filesystem(
        domain::module_context::service::ModuleContextService::new(instruments.clone()),
        instruments,
    )
}
