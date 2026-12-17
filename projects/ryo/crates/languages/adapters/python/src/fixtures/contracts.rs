//! The contracts of the language over its own ports, for this provider's own unit tests.
use super::contract::{QuietKit, RelationProbe};
use crate::domain::format_syntax::types::{
    FormatArgument, FormatCharacter, FormatFieldOrdinal, FormatFieldValue, FormatFlags,
    FormatParseResult, FormatQuantityMode, FormatSummary, ParsedFormat, PositionalConsumption,
};
use crate::domain::indent_region::interface::IndentRegionServicePort;
use crate::domain::lexical_facts::interface::{LexicalFactsServicePort, LexicalVocabulary};
use crate::domain::links::types::Linked;
use crate::domain::literal_facts::interface::LiteralFactsServicePort;
use crate::domain::lookup_path::interface::LookupPathServicePort;
use crate::domain::model_declarations::interface::ModelDeclarationsServicePort;
use crate::domain::model_definitions::interface::ModelDefinitionsServicePort;
use crate::types::ReaderViews;
use ryo_language::{
    CatalogMembership, CellsServicePort as Cells, Dictionary, FileId, FrozenDictionary,
    Instruments, InternServicePort as Dictionaries, Missing, NodeId, Position, Relation,
    RelationsItem, ReportText, RowsServicePort as Rows, Symbol, TextBytes,
    TreeLookupServicePort as TreeLookup, TreesServicePort as FileTrees,
};

use crate::domain::model_lexical::interface::ModelLexicalServicePort;
use crate::domain::model_names::interface::ModelNamesServicePort;
use crate::domain::model_names::interface::NameBatchServicePort;
use crate::domain::model_resolution::interface::ModelResolutionServicePort;

use crate::domain::model_view::interface::ModelViewServicePort;
use crate::domain::model_view::types::{PythonWalkFile, PythonWalkScratch};
use crate::domain::node::interface::NodeServicePort;
use crate::domain::relations::collections::relations::fixtures::contract;
use crate::domain::relations::collections::relations::fixtures::contract::Source;
use crate::domain::rendering::interface::RenderingServicePort;
use crate::inbound::use_cases::walk::readers::fills::interface::FillsServicePort;
use crate::outbound::brace_format::interface::BraceFormatOutboundPort;
use crate::outbound::format_syntax::interface::FormatSyntaxOutboundPort;
use crate::outbound::literal_expression::interface::LiteralExpressionOutboundPort;
use crate::settings::Settings;
use crate::types::{ModelLookups, PythonWalk};
use ryo_language::author::concepts::diagnostics::interface::DiagnosticsServicePort as DiagnosticRows;
use ryo_language::author::concepts::symbol_table::interface::SymbolTableServicePort;
use ryo_language::author::errors::FixedNamesError;
use ryo_language::author::types::ProjectDependencies;
use ryo_language::author::types::SourcePath;
use ryo_language::connection::concepts::facts::interface::{
    CatalogFillServicePort as _, FactsServicePort, FileFactsServicePort,
};
use ryo_language::connection::concepts::fillers::interface::FillersServicePort;
use ryo_language::connection::types::FactAnswer;
use ryo_language::connection::types::FillExtent;
use ryo_language::connection::types::LanguageConnection;
use ryo_language::connection::types::Recognition;
use ryo_language::project::concepts::linked::interface::LinkedServicePort;
use ryo_language::project::concepts::provider::interface::PerFileServicePort as PerFileProject;
use ryo_language::project::concepts::provider::interface::ProviderServicePort as ProjectUseCase;
use ryo_language::project::types::ReaderRoles;
use ryo_language::project::types::TextRoles;
use ryo_language::walk::concepts::bound_walk::types::WalkParts;
use ryo_language::walk::concepts::language::interface::LanguageServicePort;
use ryo_language::walk::concepts::numbered::interface::NumberedServicePort;
use ryo_language::walk::concepts::registrar::interface::RegistrarServicePort;
use ryo_language::walk::concepts::syntax::interface::SyntaxServicePort;
use ryo_language::walk::concepts::walk_provider::interface::WalkProviderServicePort;
use ryo_language::{Demand, TableFillServicePort};
use ryo_replay::PointProbe;
use std::sync::Arc;

/// Dictionary policy used by nested reader cases.
pub(crate) fn dictionaries() -> impl Dictionaries<Instruments = QuietKit> {
    ryo_provider_fixtures::dictionaries(QuietKit)
}
/// Syntax storage selected for nested reader cases.
pub(crate) fn trees() -> impl FileTrees {
    ryo_provider_fixtures::trees(QuietKit)
}

/// Shared symbol policy for both the parser and project worker.
pub(crate) fn table(kit: impl Instruments) -> impl SymbolTableServicePort + Clone + Send + Sync {
    ryo_language::author::concepts::symbol_table::factory::new(
        ryo_provider_fixtures::terms(kit.clone()),
        kit,
    )
}
/// Link a configured worker with independently selected storage.
pub(crate) fn linked<I, R>(
    worker: I,
    storage: I,
    settings: Settings,
    registrar: &R,
) -> Result<
    LanguageConnection<impl NumberedServicePort + use<I, R>, impl LinkedServicePort + use<I, R>>,
    FixedNamesError,
>
where
    I: Instruments,
    R: RegistrarServicePort,
{
    let dictionaries = ryo_provider_fixtures::dictionaries(storage);
    let words = dictionaries.clone();
    let lookup = FileTrees::lookup(registrar.trees()).clone();
    let project = worker.clone();
    let dependencies = ryo_language::factory::new(
        worker.clone(),
        move || ProjectDependencies {
            files: ryo_language::author::concepts::files::factory::new(project.clone()),
            context: ryo_language::author::concepts::project_context::factory::new(project.clone()),
        },
        move |observer: I| TextRoles {
            dictionaries: words.clone(),
            lookup: lookup.clone(),
            cells: ryo_provider_fixtures::cells(observer.clone()),
            source: ReaderRoles {
                terms: ryo_provider_fixtures::terms(observer.clone()),
                selector: ryo_language::walk::factory::new(observer.clone()),
            },
            diagnostics: ryo_language::author::concepts::diagnostics::factory::new(
                observer.clone(),
                words.clone(),
                ryo_provider_fixtures::cells(observer),
            ),
            relations: settings,
        },
    );
    crate::factory::new(
        dependencies,
        dictionaries,
        ryo_provider_fixtures::cells(worker.clone()),
        ryo_provider_fixtures::catalog(worker.clone()),
        ryo_provider_fixtures::description(worker),
        registrar,
    )
}
/// Select the ordinary registrar using the test's storage instrumentation.
pub(crate) fn ordinary(storage: impl Instruments) -> impl RegistrarServicePort {
    ryo_language::walk::concepts::registrar::factory::new(
        ryo_language::author::concepts::token_words::factory::new(
            table(storage.clone()),
            storage.clone(),
        ),
        ryo_provider_fixtures::trees(storage.clone()),
        storage,
    )
}
/// Builds the concrete `WalkProviderServicePort` over Python's default parser settings and quiet instruments.
#[must_use = "caller walks Python files through this use case"]
pub(crate) fn walk()
-> impl WalkProviderServicePort<Instruments = QuietKit, Scratch: AsMut<PythonWalkScratch>> {
    walk_with_nodes(nodes())
}

/// Expose linked ports to tests that build indexed views directly.
pub(crate) fn walk_with_nodes<G>(
    nodes: G,
) -> impl for<'file> WalkProviderServicePort<
    Instruments = QuietKit,
    Scratch: AsMut<PythonWalkScratch>,
    File<'file> = PythonWalkFile<
        'file,
        impl Send + Sync + 'static + use<G>,
        impl BraceFormatOutboundPort + use<G>,
        impl FormatSyntaxOutboundPort + use<G>,
        impl LiteralExpressionOutboundPort + use<G>,
        G,
    >,
>
where
    G: NodeServicePort + Clone + Send + Sync + 'static,
{
    crate::inbound::use_cases::walk::factory::new(
        QuietKit,
        WalkParts {
            roles: TextRoles {
                dictionaries: ryo_provider_fixtures::dictionaries(QuietKit),
                lookup: FileTrees::lookup(&ryo_provider_fixtures::trees(QuietKit)).clone(),
                cells: ryo_provider_fixtures::cells(QuietKit),
                source: ReaderRoles {
                    terms: ryo_provider_fixtures::terms(QuietKit),
                    selector: ryo_language::walk::factory::new(QuietKit),
                },
                diagnostics: ryo_language::author::concepts::diagnostics::factory::new(
                    QuietKit,
                    ryo_provider_fixtures::dictionaries(QuietKit),
                    ryo_provider_fixtures::cells(QuietKit),
                ),
                relations: Settings::default(),
            },
            constructors: (
                crate::domain::buffers::factory::new,
                crate::outbound::syntax::adapters::ruff_python_parser::factory::new,
                crate::domain::language::factory::new,
                crate::domain::syntax::factory::new,
                crate::inbound::use_cases::walk::readers::fills::factory::new,
                crate::outbound::notes::adapters::postcard::factory::new,
                crate::outbound::brace_format::adapters::ruff_literal_braceformat::factory::new,
                crate::outbound::format_syntax::adapters::ruff_literal_cformat::factory::new,
                crate::outbound::literal_expression::adapters::ruff_string_annotation::factory::new,
                move |_, _| nodes,
                crate::domain::labels::factory::new,
                crate::domain::model_declarations::factory::new,
                crate::domain::model_definitions::factory::new,
                crate::domain::model_resolution::factory::new,
                crate::domain::model_lexical::factory::new,
                crate::domain::model_frames::factory::new,
                crate::domain::model_schedule::factory::new,
                crate::domain::model_reaching::factory::new,
                crate::domain::model_flow::factory::new,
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
                dictionaries: ryo_provider_fixtures::dictionaries(QuietKit),
                lookup: FileTrees::lookup(&ryo_provider_fixtures::trees(QuietKit)).clone(),
                cells: ryo_provider_fixtures::cells(QuietKit),
                source: ReaderRoles {
                    terms: ryo_provider_fixtures::terms(QuietKit),
                    selector: ryo_language::walk::factory::new(QuietKit),
                },
                diagnostics: ryo_language::author::concepts::diagnostics::factory::new(
                    QuietKit,
                    ryo_provider_fixtures::dictionaries(QuietKit),
                    ryo_provider_fixtures::cells(QuietKit),
                ),
                relations: Settings::default(),
            },
            constructors: (
                crate::domain::buffers::factory::new,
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
                crate::domain::model_frames::factory::new,
                crate::domain::model_schedule::factory::new,
                crate::domain::model_reaching::factory::new,
                crate::domain::model_flow::factory::new,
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
            files: ryo_language::author::concepts::files::factory::new(QuietKit),
            context: ryo_language::author::concepts::project_context::factory::new(QuietKit),
        },
        &ordinary(QuietKit),
    )
}

/// Bind the worker separately from tree and dictionary storage.
pub(crate) fn probe<I>(
    worker: I,
    storage: I,
) -> RelationProbe<impl Cells, impl Dictionaries, impl NumberedServicePort, impl LinkedServicePort>
where
    I: Instruments,
{
    RelationProbe::new(
        ryo_provider_fixtures::dictionaries(storage.clone()),
        linked(
            worker,
            storage.clone(),
            Settings::default(),
            &ordinary(storage.clone()),
        )
        .expect("link python"),
        ryo_provider_fixtures::cells(storage),
    )
}

/// Select the real namespace traversal for semantic row tests.
pub(crate) fn lookup() -> impl LookupPathServicePort + Send + Sync + 'static {
    let lookups = model_lookups(scopes(), QuietKit);
    crate::domain::lookup_path::factory::new(
        spelling(),
        scopes(),
        lexical_facts(spelling(), nodes(), &lookups),
        lookups.declarations,
        lookups.definitions,
        QuietKit,
    )
}

/// The file binds x twice and reads its most recent binding.
pub(crate) const REBIND: &str = "x = 1\nx = 2\nx\n";

/// Expected identities in the source-order walk (which contains syntax nodes only).
pub(crate) fn node(position: u32) -> NodeId {
    Cells::node_id(
        &ryo_provider_fixtures::cells(QuietKit),
        FileId::from(0),
        Position::from(position),
    )
}

/// The exact sequence of occurrences or bindings emitted by a semantic projection.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Positions(pub(crate) Vec<NodeId>);

/// Observe the primary node of each relation in source order. The item fixtures check all columns.
macro_rules! observe {
    ($row:ident, $field:ident) => {
        impl ryo_language::RowsServicePort<ryo_language::$row> for Positions {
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
        &ryo_provider_fixtures::dictionaries(QuietKit),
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
        &ryo_provider_fixtures::dictionaries(QuietKit),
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

/// Select the same wire format for lexical facts and named columns.
pub(crate) fn cells() -> impl Cells + Clone + Send + Sync + 'static {
    ryo_provider_fixtures::cells(QuietKit)
}

/// Assemble relation readers for an indexed file.
pub(crate) fn direct_walk<Decl, Defs, Resolve, Q, I, L, S, Voc, Diag, G>(
    lookup: Q,
    spelling: Voc,
    diagnostics: Diag,
    model: &ModelLookups<I, S, Voc, Decl, Defs, Resolve>,
    nodes: G,
    lexical: Arc<L>,
) -> PythonWalk<
    I,
    impl FillsServicePort<I> + use<Decl, Defs, Resolve, Q, Diag, Voc, I, L, S, G>,
    impl IndentRegionServicePort
    + Send
    + Sync
    + 'static
    + use<Decl, Defs, Resolve, Q, Diag, Voc, I, L, S, G>,
    impl LiteralFactsServicePort
    + Clone
    + Send
    + Sync
    + 'static
    + use<Decl, Defs, Resolve, Q, Diag, Voc, I, L, S, G>,
    G,
    impl SyntaxServicePort + Send + Sync + 'static + use<Decl, Defs, Resolve, Q, Diag, Voc, I, L, S, G>,
    impl RenderingServicePort<Instruments = I>
    + Send
    + Sync
    + 'static
    + use<Decl, Defs, Resolve, Q, Diag, Voc, I, L, S, G>,
>
where
    G: NodeServicePort + Clone + Send + Sync + 'static,
    Diag: DiagnosticRows + Send + Sync + 'static,
    Voc: ModelNamesServicePort,
    I: Instruments,
    Decl: ModelDeclarationsServicePort + Clone + Send + Sync + 'static,
    Defs: ModelDefinitionsServicePort + Clone + Send + Sync + 'static,
    Resolve: ModelResolutionServicePort + Clone + Send + Sync + 'static,
    S: ModelLexicalServicePort + Clone + Send + Sync + 'static,
    L: LexicalFactsServicePort + Send + Sync + 'static,
    Q: TreeLookup,
{
    let instruments = model.instruments.clone();
    let literals = crate::domain::literal_facts::factory::new(
        spelling.clone(),
        nodes.clone(),
        instruments.clone(),
    );
    let vocabulary = crate::domain::syntax::factory::new(
        instruments.clone(),
        cells(),
        lookup.clone(),
        crate::domain::labels::factory::new(instruments.clone()),
        crate::inbound::use_cases::walk::fixtures::fixed_names(),
    );
    let readers = crate::factory::build_readers(
        ReaderViews {
            view: Arc::new(model.builder()),
            nodes: nodes.clone(),
            lexical,
        },
        lookup,
        spelling.clone(),
        diagnostics,
        model,
        literals.clone(),
        ryo_language::walk::factory::new(instruments.clone()),
    );
    let links = crate::domain::token_links::factory::new(instruments.clone());
    let layout =
        crate::domain::layout_facts::factory::new(nodes.clone(), links, instruments.clone());
    PythonWalk {
        vocabulary,
        renderer: crate::domain::rendering::factory::new(spelling.clone(), instruments.clone()),
        nodes: nodes.clone(),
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

/// Select lexical projections for both the relation readers and typing forms.
pub(crate) fn lexical_facts<Decl, Defs, Resolve, I, Names, G, S, Voc>(
    spelling: Voc,
    nodes: G,
    model: &ModelLookups<I, S, Names, Decl, Defs, Resolve>,
) -> Arc<
    impl LexicalFactsServicePort + Send + Sync + 'static + use<Names, Decl, Defs, Resolve, Voc, I, G, S>,
>
where
    Voc: NameBatchServicePort,
    Names: ModelNamesServicePort,
    I: Instruments,
    Decl: ModelDeclarationsServicePort + Clone + Send + Sync + 'static,
    Defs: ModelDefinitionsServicePort + Clone + Send + Sync + 'static,
    Resolve: ModelResolutionServicePort + Clone + Send + Sync + 'static,
    S: ModelLexicalServicePort + Clone + Send + Sync + 'static,
    G: NodeServicePort + Clone + Send + Sync + 'static,
{
    let instruments = model.instruments.clone();
    Arc::new(crate::domain::lexical_facts::factory::new(
        Arc::new(model.builder()),
        model.lexical.clone(),
        model.names.clone(),
        nodes,
        model.resolution.clone(),
        LexicalVocabulary {
            cells: cells(),
            batch: spelling,
            origins: crate::domain::unresolved_names::factory::new(
                ryo_provider_fixtures::terms(instruments.clone()),
                instruments.clone(),
            ),
            builtins: crate::domain::qualification::factory::new(
                crate::domain::qualification::constants::BUILTINS,
                instruments.clone(),
            ),
        },
        instruments,
    ))
}

/// Production policy for syntax positions.
pub(crate) fn nodes() -> impl NodeServicePort + Clone + Send + Sync + 'static {
    crate::domain::node::factory::new(cells(), QuietKit)
}
/// Compose the worker's name vocabulary.
pub(crate) fn names<I>(kit: I) -> impl ModelNamesServicePort
where
    I: Instruments,
{
    crate::domain::model_names::factory::new(
        ryo_provider_fixtures::dictionaries(kit.clone()),
        crate::domain::unresolved_names::factory::new(
            ryo_provider_fixtures::terms(kit.clone()),
            kit.clone(),
        ),
        kit,
    )
}
/// Names using the unrecorded fixture kit.
pub(crate) fn spelling() -> impl ModelNamesServicePort {
    names(QuietKit)
}
/// Worker used by syntax-only fixtures.
pub(crate) fn scopes() -> impl ModelLexicalServicePort + Clone + Send + Sync + 'static {
    crate::domain::model_lexical::factory::new(spelling(), QuietKit)
}
/// Compose the worker's namespace lookups with the selected lexical projection.
pub(crate) fn model_lookups<I, L>(
    lexical: L,
    instruments: I,
) -> ModelLookups<
    I,
    L,
    impl ModelNamesServicePort,
    impl ModelDeclarationsServicePort + Clone + Send + Sync + 'static,
    impl ModelDefinitionsServicePort + Clone + Send + Sync + 'static,
    impl ModelResolutionServicePort + Clone + Send + Sync + 'static,
>
where
    I: Instruments,
    L: ModelLexicalServicePort + Clone + Send + Sync + 'static,
{
    let names = names(instruments.clone());
    let declarations =
        crate::domain::model_declarations::factory::new(lexical.clone(), instruments.clone());
    let definitions = crate::domain::model_definitions::factory::new(
        lexical.clone(),
        declarations.clone(),
        names.clone(),
        instruments.clone(),
    );
    let resolution = crate::domain::model_resolution::factory::new(
        lexical.clone(),
        declarations.clone(),
        definitions.clone(),
        names.clone(),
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
/// Materialize the default semantic passes behind a single worker.
pub(crate) fn model_builder<I>(kit: I) -> impl ModelViewServicePort<Instruments = I> + Clone
where
    I: Instruments,
{
    let lexical = crate::domain::model_lexical::factory::new(names(kit.clone()), kit.clone());
    model_lookups(lexical, kit).builder()
}

/// Open a measured fact writer with the worker's cell policy.
pub(crate) fn policies<I>(kit: I) -> impl FactsServicePort<I>
where
    I: Instruments,
{
    ryo_language::connection::concepts::facts::factory::new(
        ryo_language::connection::concepts::filler_writer::factory::new(
            ryo_provider_fixtures::cells(kit.clone()),
            kit.clone(),
        ),
        kit,
    )
}
/// Borrow one worker for the duration of a test visit.
pub(crate) fn bind<'a, W, F>(policies: &'a F, worker: &'a W) -> F::Session<'a, W>
where
    W: FillersServicePort,
    F: FactsServicePort<W::Instruments>,
{
    F::Session::from((policies, worker))
}
/// Bind the catalog sink before making an individual request.
pub(crate) fn fill<F>(
    facts: &mut F,
    relation: Relation,
    demand: &Demand,
    words: &mut Dictionary,
    rows: &mut impl TableFillServicePort,
) -> FactAnswer
where
    F: FileFactsServicePort,
{
    F::Fill::from((facts, rows)).fill(relation, demand, words)
}

/// Build a direct reader independently of the opaque visit adapter.
pub(crate) fn indexed() -> PythonWalk<
    QuietKit,
    impl FillsServicePort<QuietKit>,
    impl IndentRegionServicePort + Send + Sync + 'static,
    impl LiteralFactsServicePort + Clone + Send + Sync + 'static,
    impl NodeServicePort + Clone + Send + Sync + 'static,
    impl SyntaxServicePort + Send + Sync + 'static,
    impl RenderingServicePort<Instruments = QuietKit> + Send + Sync + 'static,
> {
    let lookups = model_lookups(scopes(), QuietKit);
    direct_walk(
        FileTrees::lookup(&ryo_provider_fixtures::trees(QuietKit)).clone(),
        lookups.names.clone(),
        ryo_language::author::concepts::diagnostics::factory::new(
            QuietKit,
            ryo_provider_fixtures::dictionaries(QuietKit),
            ryo_provider_fixtures::cells(QuietKit),
        ),
        &lookups,
        nodes(),
        lexical_facts(spelling(), nodes(), &lookups),
    )
}
