//! The contracts of the language over its own ports, for this provider's own unit tests.
use super::contract::{QuietKit, RelationProbe};
use crate::domain::fact_notes::interface::FactNotesServicePort;
use crate::domain::format_syntax::interface::FormatSyntaxServicePort;
use crate::domain::format_syntax::types::{
    FormatArgument, FormatCharacter, FormatFieldOrdinal, FormatFieldValue, FormatFlags,
    FormatParseResult, FormatQuantityMode, FormatSummary, ParsedFormat, PositionalConsumption,
};
use crate::domain::indent_region::interface::IndentRegionServicePort;
use crate::domain::links::types::Linked;
use crate::domain::literal_expression_parsing::interface::LiteralExpressionParsingServicePort;
use crate::domain::lookup_path::interface::LookupPathServicePort;
use crate::domain::model_lexical::service::ModelLexicalService;
use crate::domain::model_names::interface::NameBatchServicePort;
use crate::domain::model_names::service::ModelNamesService;
use crate::domain::model_view::interface::ParsedModuleServicePort;
use crate::domain::raw_format::interface::RawFormatServicePort;
use crate::domain::relations::collections::relations::fixtures::contract;
use crate::domain::relations::collections::relations::fixtures::contract::Source;
use crate::domain::rendering::interface::RenderingServicePort;
use crate::domain::standard_format_spec::interface::StandardFormatSpecServicePort;
use crate::inbound::use_cases::walk::readers::fills::interface::FillsServicePort;
use crate::inbound::use_cases::walk::use_case::{
    PythonWalkScratch, WalkPorts, WalkProviderService,
};
use crate::outbound::brace_format::interface::BraceFormatOutboundPort;
use crate::outbound::format_syntax::interface::FormatSyntaxOutboundPort;
use crate::outbound::literal_expression::interface::LiteralExpressionOutboundPort;
use crate::outbound::notes::interface::NotesOutboundPort;
use crate::settings::Settings;
use crate::types::{PythonSemantics, SemanticProvider};
use ryo_language::project::interface::{PerFileProject, ProjectUseCase};
use ryo_language::walk::interface::{
    LanguageServicePort, SyntaxServicePort, WalkProviderServicePort,
};
use ryo_language::{
    CatalogMembership, Cells, CellsService, DiagnosticRowsService, Dictionaries, Dictionary,
    FileId, FileTrees, FillExtent, FixedNamesError, FrozenDictionary, Instruments,
    LanguageConnection, Missing, NodeId, OrdinaryRegistration, Position, ProjectDependencies,
    ProjectInputsServicePort as _, Recognition, RelationsItem, ReportText, Rows, SourcePath,
    Symbol, SymbolTableService, TextBytes, TextRoles, WalkParts, WalkSelection,
};
use ryo_replay::PointProbe;

/// Link the production worker and dictionary with independently chosen instruments.
pub(crate) fn linked<I>(worker: I, storage: I) -> Result<LanguageConnection, FixedNamesError>
where
    I: Instruments,
{
    let dictionaries = ryo_language::testing::dictionaries::factory::new(storage.clone());
    let trees = ryo_language::testing::trees::factory::new(storage);
    let words = dictionaries.clone();
    let lookup = FileTrees::lookup(&trees).clone();
    let project = worker.clone();
    let dependencies = ryo_language::factory::new(WalkSelection {
        instruments: worker.clone(),
        project: move || ProjectDependencies {
            files: ryo_language::factory::new(project.clone()).files(),
            context: ryo_language::factory::new(project.clone()).context(),
        },
        worker: move |observer| TextRoles {
            dictionaries: words.clone(),
            lookup: lookup.clone(),
            cells: CellsService,
            source: (),
            diagnostics: DiagnosticRowsService::new(observer, words.clone()),
            relations: Settings::default(),
        },
    })
    .registration();
    crate::factory::new(
        worker,
        dependencies,
        dictionaries,
        &mut OrdinaryRegistration(SymbolTableService, trees),
    )
}

/// Keep the worker's selected ports visible to tests of indexed file views.
type FixtureWalk<S, N, B, F, L, A, E, R, D, P, T, U, Voc, Y, Render, Writer> = WalkProviderService<
    WalkPorts<S, N, QuietKit, B, F, L, A, E, R, D, P, T, U, Voc, Y, Render, Writer>,
>;

/// Builds the concrete `WalkProviderServicePort` over Python's default parser settings and quiet instruments.
#[must_use = "caller walks Python files through this use case"]
pub(crate) fn walk()
-> impl WalkProviderServicePort<Instruments = QuietKit, Scratch = PythonWalkScratch> {
    walk_with_nodes(crate::domain::node::factory::new())
}

/// Syntax reader chosen by the same provider that owns the indexed file type.
type FixtureNodes = <PythonSemantics as SemanticProvider<QuietKit>>::Nodes;

/// Expose linked ports to tests that build indexed views directly.
pub(crate) fn walk_with_nodes(
    nodes: FixtureNodes,
) -> FixtureWalk<
    impl ParsedModuleServicePort<QuietKit>,
    impl NotesOutboundPort,
    impl BraceFormatOutboundPort,
    impl FormatSyntaxOutboundPort,
    impl LiteralExpressionOutboundPort,
    impl LanguageServicePort + Send + Sync + 'static,
    impl FactNotesServicePort,
    impl FillsServicePort<QuietKit>,
    impl FormatSyntaxServicePort<Nodes = FixtureNodes> + Send + Sync + 'static,
    impl RawFormatServicePort<Nodes = FixtureNodes> + Send + Sync + 'static,
    impl LiteralExpressionParsingServicePort<Nodes = FixtureNodes> + Send + Sync + 'static,
    impl IndentRegionServicePort + Send + Sync + 'static,
    impl NameBatchServicePort,
    impl SyntaxServicePort + Send + Sync + 'static,
    impl RenderingServicePort<Instruments = QuietKit> + Send + Sync + 'static,
    impl StandardFormatSpecServicePort + Send + Sync + 'static,
> {
    crate::inbound::use_cases::walk::factory::new(
        QuietKit,
        WalkParts {
            roles: TextRoles {
                dictionaries: ryo_language::testing::dictionaries::factory::new(QuietKit),
                lookup: FileTrees::lookup(&ryo_language::testing::trees::factory::new(QuietKit))
                    .clone(),
                cells: CellsService,
                source: (),
                diagnostics: DiagnosticRowsService::new(
                    QuietKit,
                    ryo_language::testing::dictionaries::factory::new(QuietKit),
                ),
                relations: Settings::default(),
            },
            constructors: (
                crate::outbound::syntax::adapters::ruff_python_parser::factory::new,
                crate::domain::language::factory::new,
                crate::domain::syntax::factory::new,
                crate::inbound::use_cases::walk::readers::fills::factory::new,
                crate::outbound::notes::adapters::postcard::factory::new,
                crate::outbound::brace_format::adapters::ruff_literal_braceformat::factory::new,
                crate::outbound::format_syntax::adapters::ruff_literal_cformat::factory::new,
                crate::outbound::literal_expression::adapters::ruff_string_annotation::factory::new,
                move || nodes,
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
                crate::domain::expression_fields::factory::new,
                crate::domain::node_fields::factory::new,
                crate::domain::string_annotations::factory::new,
                crate::domain::semantic_syntax::factory::new,
                crate::domain::fact_notes::factory::new,
                crate::domain::brace_grammar::factory::new,
                crate::domain::percent_grammar::factory::new,
                crate::factory::build_readers,
            ),
        },
    )
}

/// Recognize only a caller-selected path.
struct SelectedFile;

impl LanguageServicePort for SelectedFile {
    fn recognizes(&self, path: SourcePath<'_>) -> Recognition {
        if path.as_ref() == "selected.probe" {
            Recognition::Reads
        } else {
            Recognition::Declines
        }
    }
}

/// Keep the production worker graph while substituting its recognition policy.
pub(crate) fn selected_walk() -> impl WalkProviderServicePort {
    crate::inbound::use_cases::walk::factory::new(
        QuietKit,
        WalkParts {
            roles: TextRoles {
                dictionaries: ryo_language::testing::dictionaries::factory::new(QuietKit),
                lookup: FileTrees::lookup(&ryo_language::testing::trees::factory::new(QuietKit))
                    .clone(),
                cells: CellsService,
                source: (),
                diagnostics: DiagnosticRowsService::new(
                    QuietKit,
                    ryo_language::testing::dictionaries::factory::new(QuietKit),
                ),
                relations: Settings::default(),
            },
            constructors: (
                crate::outbound::syntax::adapters::ruff_python_parser::factory::new,
                |_| SelectedFile,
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
                crate::domain::expression_fields::factory::new,
                crate::domain::node_fields::factory::new,
                crate::domain::string_annotations::factory::new,
                crate::domain::semantic_syntax::factory::new,
                crate::domain::fact_notes::factory::new,
                crate::domain::brace_grammar::factory::new,
                crate::domain::percent_grammar::factory::new,
                crate::factory::build_readers,
            ),
        },
    )
}

/// Builds the concrete `ProjectUseCase` with all five Python manifest adapters.
#[must_use = "caller resolves Python project manifests through this use case"]
pub(crate) fn project() -> impl ProjectUseCase<Derived = Linked> + PerFileProject {
    crate::factory::build_project(
        QuietKit,
        ProjectDependencies {
            files: ryo_language::factory::new(QuietKit).files(),
            context: ryo_language::factory::new(QuietKit).context(),
        },
    )
}

/// Bind the worker separately from tree and dictionary storage.
pub(crate) fn probe<I>(worker: I, storage: I) -> RelationProbe<impl Cells, impl Dictionaries>
where
    I: Instruments,
{
    RelationProbe::new(
        ryo_language::testing::dictionaries::factory::new(storage.clone()),
        linked(worker, storage).expect("link python"),
        CellsService,
    )
}

/// Select the real namespace traversal for semantic row tests.
pub(crate) fn lookup() -> impl LookupPathServicePort + Send + Sync + 'static {
    let lookups = crate::factory::model_lookups(ModelLexicalService, QuietKit);
    crate::domain::lookup_path::factory::new(
        crate::domain::model_names::factory::new(
            ModelNamesService,
            ryo_language::testing::dictionaries::factory::new(QuietKit),
            QuietKit,
        ),
        ModelLexicalService,
        crate::factory::lexical_facts(
            crate::domain::model_names::factory::new(
                ModelNamesService,
                ryo_language::testing::dictionaries::factory::new(QuietKit),
                QuietKit,
            ),
            crate::domain::node::factory::new(),
            &lookups,
        ),
        lookups.declarations,
        lookups.definitions,
        QuietKit,
    )
}

/// The file binds x twice and reads its most recent binding.
pub(crate) const REBIND: &str = "x = 1\nx = 2\nx\n";

/// Expected identities in the source-order walk (which contains syntax nodes only).
pub(crate) fn node(position: u32) -> NodeId {
    Cells::node_id(&CellsService, FileId::from(0), Position::from(position))
}

/// The exact sequence of occurrences or bindings emitted by a semantic projection.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Positions(pub(crate) Vec<NodeId>);

/// Observe the primary node of each relation in source order. The item fixtures check all columns.
macro_rules! observe {
    ($row:ident, $field:ident) => {
        impl ryo_language::Rows<ryo_language::$row> for Positions {
            fn write(&mut self, row: ryo_language::$row) {
                self.0.push(row.$field);
            }
            fn partial(
                &mut self,
                cause: ryo_language::ReportText<'_>,
                missing: ryo_language::Missing,
            ) {
                panic!("unexpected partial {cause:?} {missing:?}");
            }
            fn partial_at(
                &mut self,
                file: ryo_language::FileId,
                cause: ryo_language::ReportText<'_>,
                missing: ryo_language::Missing,
            ) {
                panic!("unexpected partial {file:?} {cause:?} {missing:?}");
            }
        }
    };
}
observe!(ScopeRow, child);
observe!(ReferenceRow, occurrence);
observe!(ResolvesRow, definition);
observe!(DefinesRow, id);
observe!(QualifiedNameRow, id);
observe!(FormatSpecificationRow, id);
observe!(BindingEventRow, occurrence);
observe!(BindingReadRow, reference);
observe!(BindingResolutionRow, event);
observe!(BindingShadowRow, binding);
observe!(BindingUseRow, binding);
observe!(LookupScopeRow, scope);
observe!(ImplicitSymbolRow, scope);

/// Record a projection's output and whether it reported missing rows.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Projected<T> {
    /// Rows in emission order.
    pub(crate) rows: Vec<T>,
    /// Number of partial reports.
    pub(crate) partial: usize,
}

impl<T> Default for Projected<T> {
    fn default() -> Self {
        Self {
            rows: Vec::new(),
            partial: 0,
        }
    }
}

impl<T> Rows<T> for Projected<T> {
    fn write(&mut self, row: T) {
        self.rows.push(row);
    }

    fn partial(&mut self, _cause: ReportText<'_>, _missing: Missing) {
        self.partial += 1;
    }

    fn partial_at(&mut self, _file: FileId, report: ReportText<'_>, missing: Missing) {
        self.partial(report, missing);
    }
}

/// Predeclare the projection vocabulary independently of writer traversal order.
/// Reserve symbol zero for the fixed empty word before interning other labels.
pub(crate) fn projection_words() -> Dictionary {
    let mut words = Dictionaries::layer(
        &ryo_language::testing::dictionaries::factory::new(QuietKit),
        &FrozenDictionary::default(),
    );
    for text in [
        "",
        "decoded-string",
        "deferred-type-expression",
        "malformed",
        "none",
        "parsed",
        "percent-string",
        "positional",
        "python-string-annotation",
        "s",
        "unknown",
        "whole-host",
    ] {
        let _declared = symbol(&mut words, text);
    }
    words
}

/// Verify every captured row and the nested writer on the production worker recorder.
pub(crate) fn projection_point<Item>(
    name: &'static str,
    relation: &'static str,
    extent: FillExtent,
    files: &'static [(&'static str, &'static str)],
) where
    Item: RelationsItem,
    CatalogMembership: From<[Item; 0]>,
{
    let point = PointProbe::new(name);
    let reader = probe(point.worker(), point.storage());
    let source = Source::Fixture(files, crate::fixtures::relations::named(relation));
    let count = contract::check_extent(source, extent, |path, text| {
        point
            .verify_once(|| reader.reading::<Item>(path, text))
            .expect("one nested writer on the worker")
    });
    assert!(count > 0, "{name} must exercise row projection");
}

/// Encode independently specified vocabulary in the fixture dictionary.
pub(crate) fn symbol(words: &mut Dictionary, text: &str) -> Symbol {
    Symbol::from(u32::from(Dictionaries::intern(
        &ryo_language::testing::dictionaries::factory::new(QuietKit),
        words,
        TextBytes::from(text.as_bytes()),
    )))
}

/// The one plain positional conversion in a percent-s fixture.
pub(crate) fn positional_string() -> FormatParseResult {
    FormatParseResult::Parsed(ParsedFormat {
        fields: vec![FormatFieldValue {
            ordinal: FormatFieldOrdinal(0),
            argument: FormatArgument::Positional,
            conversion: FormatCharacter('s'),
            width: FormatQuantityMode::None,
            precision: FormatQuantityMode::None,
            flags: FormatFlags::default(),
        }],
        summary: FormatSummary {
            positional_consumption: PositionalConsumption(1),
            ..FormatSummary::default()
        },
    })
}

/// Compose the production name encoder for unit fixtures.
pub(crate) fn spelling() -> impl NameBatchServicePort {
    crate::domain::model_names::factory::new(
        ModelNamesService,
        ryo_language::testing::dictionaries::factory::new(QuietKit),
        QuietKit,
    )
}
