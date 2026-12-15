//! The contracts of the language over its own ports, for this provider's own unit tests.

use super::contract::QuietKit;
use crate::domain::format_syntax::interface::FormatSyntaxServicePort;
use crate::domain::literal_expression_parsing::interface::LiteralExpressionParsingServicePort;
use crate::domain::model_lexical::service::ModelLexicalService;
use crate::domain::model_view::interface::ParsedModuleServicePort;
use crate::domain::raw_format::interface::RawFormatServicePort;
use crate::inbound::use_cases::walk::use_case::{WalkPorts, WalkProviderService};
use crate::outbound::brace_format::interface::BraceFormatOutboundPort;
use crate::outbound::format_syntax::interface::FormatSyntaxOutboundPort;
use crate::outbound::literal_expression::interface::LiteralExpressionOutboundPort;
use crate::outbound::notes::interface::NotesOutboundPort;
use crate::settings::Settings;
use crate::types::{PythonSemantics, SemanticProvider};
use ryo_language::ProjectInputsServicePort as _;
use ryo_language::project::interface::{PerFileProject, ProjectUseCase};

/// Link the production worker and dictionary with independently chosen instruments.
pub(crate) fn linked<I>(
    worker: I,
    storage: I,
) -> Result<ryo_language::LanguageConnection, ryo_language::FixedNamesError>
where
    I: ryo_language::Instruments,
{
    let dictionaries = ryo_language::testing::dictionaries::factory::new(storage.clone());
    let trees = ryo_language::testing::trees::factory::new(storage);
    let words = dictionaries.clone();
    let lookup = ryo_language::FileTrees::lookup(&trees).clone();
    let project = worker.clone();
    let dependencies = ryo_language::factory::new(ryo_language::WalkSelection {
        instruments: worker.clone(),
        project: move || ryo_language::ProjectDependencies {
            files: ryo_language::factory::new(project.clone()).files(),
            context: ryo_language::factory::new(project.clone()).context(),
        },
        worker: move |observer| ryo_language::TextRoles {
            dictionaries: words.clone(),
            lookup: lookup.clone(),
            cells: ryo_language::CellsService,
            source: (),
            diagnostics: ryo_language::DiagnosticRowsService::new(observer, words.clone()),
            relations: Settings::default(),
        },
    })
    .registration();
    crate::factory::new(
        worker,
        dependencies,
        dictionaries,
        &mut ryo_language::OrdinaryRegistration(ryo_language::SymbolTableService, trees),
    )
}

/// Keep the worker's selected ports visible to tests of indexed file views.
type FixtureWalk<S, N, B, F, L, A, E, R, D, P, T, U, Voc, Y, Render, Writer> = WalkProviderService<
    WalkPorts<S, N, QuietKit, B, F, L, A, E, R, D, P, T, U, Voc, Y, Render, Writer>,
>;

/// Builds the concrete `WalkProviderServicePort` over Python's default parser settings and quiet instruments.
#[must_use = "caller walks Python files through this use case"]
pub(crate) fn walk() -> impl ryo_language::walk::interface::WalkProviderServicePort<
    Instruments = QuietKit,
    Scratch = crate::inbound::use_cases::walk::use_case::PythonWalkScratch,
> {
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
    impl ryo_language::walk::interface::LanguageServicePort + Send + Sync + 'static,
    impl crate::domain::fact_notes::interface::FactNotesServicePort,
    impl crate::inbound::use_cases::walk::readers::fills::interface::FillsServicePort<QuietKit>,
    impl FormatSyntaxServicePort<Nodes = FixtureNodes> + Send + Sync + 'static,
    impl RawFormatServicePort<Nodes = FixtureNodes> + Send + Sync + 'static,
    impl LiteralExpressionParsingServicePort<Nodes = FixtureNodes> + Send + Sync + 'static,
    impl crate::domain::indent_region::interface::IndentRegionServicePort + Send + Sync + 'static,
    impl crate::domain::model_names::interface::NameBatchServicePort,
    impl ryo_language::walk::interface::SyntaxServicePort + Send + Sync + 'static,
    impl crate::domain::rendering::interface::RenderingServicePort<Instruments = QuietKit>
    + Send
    + Sync
    + 'static,
    impl crate::domain::standard_format_spec::interface::StandardFormatSpecServicePort
    + Send
    + Sync
    + 'static,
> {
    crate::inbound::use_cases::walk::factory::new(
        QuietKit,
        ryo_language::WalkParts {
            roles: ryo_language::TextRoles {
                dictionaries: ryo_language::testing::dictionaries::factory::new(QuietKit),
                lookup: ryo_language::FileTrees::lookup(
                    &ryo_language::testing::trees::factory::new(QuietKit),
                )
                .clone(),
                cells: ryo_language::CellsService,
                source: (),
                diagnostics: ryo_language::DiagnosticRowsService::new(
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
                crate::domain::type_facts::factory::new,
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

impl ryo_language::walk::interface::LanguageServicePort for SelectedFile {
    fn recognizes(&self, path: ryo_language::SourcePath<'_>) -> ryo_language::Recognition {
        if path.as_ref() == "selected.probe" {
            ryo_language::Recognition::Reads
        } else {
            ryo_language::Recognition::Declines
        }
    }
}

/// Keep the production worker graph while substituting its recognition policy.
pub(crate) fn selected_walk() -> impl ryo_language::walk::interface::WalkProviderServicePort {
    crate::inbound::use_cases::walk::factory::new(
        QuietKit,
        ryo_language::WalkParts {
            roles: ryo_language::TextRoles {
                dictionaries: ryo_language::testing::dictionaries::factory::new(QuietKit),
                lookup: ryo_language::FileTrees::lookup(
                    &ryo_language::testing::trees::factory::new(QuietKit),
                )
                .clone(),
                cells: ryo_language::CellsService,
                source: (),
                diagnostics: ryo_language::DiagnosticRowsService::new(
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
                crate::domain::type_facts::factory::new,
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
pub(crate) fn project()
-> impl ProjectUseCase<Derived = crate::domain::links::types::Linked> + PerFileProject {
    crate::factory::build_project(
        QuietKit,
        ryo_language::ProjectDependencies {
            files: ryo_language::factory::new(QuietKit).files(),
            context: ryo_language::factory::new(QuietKit).context(),
        },
    )
}

/// Bind the worker separately from tree and dictionary storage.
pub(crate) fn probe<I>(
    worker: I,
    storage: I,
) -> super::contract::RelationProbe<impl ryo_language::Cells, impl ryo_language::Dictionaries>
where
    I: ryo_language::Instruments,
{
    super::contract::RelationProbe::new(
        ryo_language::testing::dictionaries::factory::new(storage.clone()),
        linked(worker, storage).expect("link python"),
        ryo_language::CellsService,
    )
}

/// Select the real namespace traversal for semantic row tests.
pub(crate) fn lookup()
-> impl crate::domain::lookup_path::interface::LookupPathServicePort + Send + Sync + 'static {
    let lookups = crate::factory::model_lookups(ModelLexicalService, QuietKit);
    crate::domain::lookup_path::factory::new(
        crate::domain::model_names::factory::new(
            crate::domain::model_names::service::ModelNamesService,
            ryo_language::testing::dictionaries::factory::new(QuietKit),
            QuietKit,
        ),
        ModelLexicalService,
        crate::factory::lexical_facts(
            crate::domain::model_names::factory::new(
                crate::domain::model_names::service::ModelNamesService,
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
pub(crate) fn node(position: u32) -> ryo_language::NodeId {
    ryo_language::Cells::node_id(
        &ryo_language::CellsService,
        ryo_language::FileId::from(0),
        ryo_language::Position::from(position),
    )
}

/// The exact sequence of occurrences or bindings emitted by a semantic projection.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Positions(pub(crate) Vec<ryo_language::NodeId>);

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

impl<T> ryo_language::Rows<T> for Projected<T> {
    fn write(&mut self, row: T) {
        self.rows.push(row);
    }

    fn partial(&mut self, _cause: ryo_language::ReportText<'_>, _missing: ryo_language::Missing) {
        self.partial += 1;
    }

    fn partial_at(
        &mut self,
        _file: ryo_language::FileId,
        report: ryo_language::ReportText<'_>,
        missing: ryo_language::Missing,
    ) {
        self.partial(report, missing);
    }
}

/// Predeclare the projection vocabulary independently of writer traversal order.
/// Reserve symbol zero for the fixed empty word before interning other labels.
pub(crate) fn projection_words() -> ryo_language::Dictionary {
    let mut words = ryo_language::Dictionaries::layer(
        &ryo_language::testing::dictionaries::factory::new(QuietKit),
        &ryo_language::FrozenDictionary::default(),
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
    extent: ryo_language::FillExtent,
    files: &'static [(&'static str, &'static str)],
) where
    Item: ryo_language::RelationsItem,
    ryo_language::CatalogMembership: From<[Item; 0]>,
{
    use crate::domain::relations::collections::relations::fixtures::contract::{self, Source};
    let point = ryo_replay::PointProbe::new(name);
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
pub(crate) fn symbol(words: &mut ryo_language::Dictionary, text: &str) -> ryo_language::Symbol {
    ryo_language::Symbol::from(u32::from(ryo_language::Dictionaries::intern(
        &ryo_language::testing::dictionaries::factory::new(QuietKit),
        words,
        ryo_language::TextBytes::from(text.as_bytes()),
    )))
}

/// The one plain positional conversion in a percent-s fixture.
pub(crate) fn positional_string() -> crate::domain::format_syntax::types::FormatParseResult {
    use crate::domain::format_syntax::types::{
        FormatArgument, FormatCharacter, FormatFieldOrdinal, FormatFieldValue, FormatFlags,
        FormatParseResult, FormatQuantityMode, FormatSummary, ParsedFormat, PositionalConsumption,
    };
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
pub(crate) fn spelling() -> impl crate::domain::model_names::interface::NameBatchServicePort {
    crate::domain::model_names::factory::new(
        crate::domain::model_names::service::ModelNamesService,
        ryo_language::testing::dictionaries::factory::new(QuietKit),
        QuietKit,
    )
}
