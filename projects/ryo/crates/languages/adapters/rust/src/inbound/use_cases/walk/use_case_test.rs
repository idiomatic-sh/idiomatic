//! Behavioral tests for the `walk` use case: recognition, coverage, vocabulary, error propagation,
//! demand handling (`Columns` and `Exists`), and unsupported named relations.
use super::fixtures;
use super::fixtures::{CountingKit, FillProbe, FillSummary, UnsupportedNamedVisitor};
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Matched, Word};
use crate::domain::file_view::interface::{FileViewServicePort, RelationScopeServicePort};
use crate::domain::file_view::types::RustTree;
use crate::domain::file_view::types::{FileParts, RustFile, VisitScope};
use crate::domain::mention::constants::MENTION;
use crate::domain::navigation::interface::NavigationServicePort as _;
use crate::domain::nodes::types::Node;
use crate::domain::scopes::interface::ScopesServicePort;
use crate::domain::scopes::types::{EnclosingFunction, Namelessness};
use crate::domain::spelling::types::{Names, RustSpelling};
use crate::domain::syntax::types as syntax_types;
use crate::domain::syntax::types::Kind;
use crate::domain::tokens::types::Token;
use crate::fixtures::contract::{ColumnSink, QuietKit};
use crate::fixtures::contracts;
use crate::fixtures::decode::{Cell, Change, RewrittenNumber, Selected};
use crate::lib_test::observe::Observe as _;
use contracts::RustLanguageInputs;
use ryo_language::AbsenceCause;
use ryo_language::CatalogServicePort as _;
use ryo_language::CellsServicePort as _;
use ryo_language::ColumnNumber;
use ryo_language::ColumnSet;
use ryo_language::Comment;
use ryo_language::Count;
use ryo_language::Demand;
use ryo_language::Dictionary;
use ryo_language::FileColumns;
use ryo_language::FileId;
use ryo_language::Flag;
use ryo_language::Function;
use ryo_language::KindBits;
use ryo_language::LookupServicePort as Lookup;
use ryo_language::NameRef;
use ryo_language::NameText;
use ryo_language::NodeId;
use ryo_language::NumericLiteral;
use ryo_language::Position;
use ryo_language::Relation;
use ryo_language::RelationsItem as _;
use ryo_language::Scope;
use ryo_language::StringLiteral;
use ryo_language::Symbol;
use ryo_language::TextBytes;
use ryo_language::TextCarriage;
use ryo_language::TextId;
use ryo_language::TextLookup;
use ryo_language::TreeReadServicePort as TreeRead;
use ryo_language::TreesServicePort as FileTrees;
use ryo_language::author::concepts::symbol_table::interface::SymbolTableServicePort as _;
use ryo_language::author::concepts::symbol_table::types::SymbolText;
use ryo_language::author::concepts::symbol_table::types::Symbols;
use ryo_language::author::types::ByteSlice;
use ryo_language::author::types::SourcePath;
use ryo_language::connection::concepts::facts::interface::{
    CatalogFillServicePort as _, FileFactsServicePort,
};
use ryo_language::connection::concepts::fillers::interface::FillersServicePort as Fillers;
use ryo_language::connection::concepts::source_words::types::SourceWords;
use ryo_language::connection::concepts::typed_reader::interface::{
    ConsumeServicePort, NumberedConsumerServicePort, VisitServicePort as _,
};
use ryo_language::connection::concepts::typed_reader::types::NumberedFile;
use ryo_language::connection::concepts::vocabulary::types::DeclaredColumn;
use ryo_language::connection::concepts::vocabulary::types::Spelling as WordSpelling;
use ryo_language::connection::concepts::vocabulary::types::WordForm;
use ryo_language::connection::concepts::walk_engine::interface::{
    NumberedReaderServicePort, WalkEngineServicePort,
};
use ryo_language::connection::errors::WalkError;
use ryo_language::connection::types::Coverage;
use ryo_language::connection::types::FileRelation;
use ryo_language::connection::types::FillExtent;
use ryo_language::connection::types::LanguageNaming;
use ryo_language::connection::types::NoteRequest;
use ryo_language::connection::types::Recognition;
use ryo_language::connection::types::VisitRequest;
use ryo_language::connection::types::WalkRequest;
use ryo_language::connection::types::WordRequest;
use ryo_language::connection::types::{FactAnswer, Fill};
use ryo_language::connection::types::{FieldRequest, FillDemand};
use ryo_language::walk::concepts::syntax_stream::schema::ScopedAnnotation;
use ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort;
use ryo_language::walk::concepts::syntax_tree_provider::interface::{
    SyntaxTreeProviderServicePort as _, SyntaxTreeSessionServicePort as _,
};
use ryo_language::walk::concepts::tree_consumer::interface::{
    TreeConsumerServicePort, TreeWalkServicePort,
};
use ryo_language::walk::concepts::walk_provider::interface::WalkProviderServicePort;
use ryo_language::walk::concepts::walk_provider::interface::WalkServicePort as _;
use ryo_language::walk::concepts::{
    policy::interface::PolicyServicePort as _,
    syntax_stream::schema::{Compatibility, Disposition, SuppressionRequest, SyntaxValue},
};
use ryo_language::{ByteSpan, SuppressionKind, SyntaxProperty, TokenDemand};
use ryo_language::{FunctionRow, ScopeRow};
use std::collections::HashSet;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

/// Scenarios exercised against `WalkUseCase` and `Fillers`.
#[derive(Clone, Copy)]
enum Given {
    /// Verify warnings only controls warning levels.
    Levels,
    /// Verify expression structure and effects.
    Expressions,
    /// Verifies `KIND_COUNT` equals Rust's fixed 326 grammar kinds (169 nodes + 156 tokens + 1 extra).
    KindCount,
    /// Verifies `Ident` carries text while `Error` omits it.
    Spells,
    /// Verifies `.rs` files are recognized while non-Rust files are declined.
    Recognition,
    /// A selected recognizer can decline a native Rust path.
    SelectedRecognition,
    /// The same file view reaches direct readers and nested row writers.
    SelectedView,
    /// Verifies `token_link` and `annotation_evaluation` report `Absent(NotYetRead)`.
    CoverageAbsent,
    /// Verifies `Demand::Columns` fills all 4 columns of `function` and answers `Answered(Asked)`.
    DemandColumns,
    /// The structural index is requested only for shape rows.
    ShapeDemand,
    /// Verifies `Demand::Exists` fills `function` and answers `Answered(Asked)`.
    DemandExists,
    /// Verifies requesting an unknown named relation returns `WalkError::Unsupported`.
    UnsupportedNamed,
    /// Verifies requesting `mention` with a mismatched column list returns `WalkError::Unsupported`.
    MismatchedNamedColumns,
    /// Verifies the linked walk wrapper accepts `LanguageNaming::Named` on Rust files.
    WalkAcceptsNamed,
    /// Verifies `WalkError::Library` propagates when the syntax port fails.
    LibraryError,
    /// Verifies `rust.walk.syntax` instrument span is closed even when syntax reading returns `Err`.
    ErrorClosesSpan,
    /// Verifies every declared `SourceWords` column's emitted identifiers appear in Rust's token words.
    SourceWordsDeclaredColumns,
}

/// Case input type.
type Input = Given;
/// Case value type.
type Value = &'static str;
/// Case failure type.
type Failure = WalkError;

/// Table of `walk` behavioral cases.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("warnings_only_controls_warning_levels"),
        word: Word::Succeeds,
        input: || Given::Levels,
        expect: Expect::Value("verified"),
    },
    Case {
        name: CaseName("expression_structure_and_effects"),
        word: Word::Succeeds,
        input: || Given::Expressions,
        expect: Expect::Value("verified"),
    },
    Case {
        name: CaseName("the_kind_count_is_the_count_of_the_language_s_kinds"),
        word: Word::Succeeds,
        input: || Given::KindCount,
        expect: Expect::Value("326"),
    },
    Case {
        name: CaseName("a_token_spells_its_text_and_an_error_element_does_not"),
        word: Word::Succeeds,
        input: || Given::Spells,
        expect: Expect::Value("carries,omitted"),
    },
    Case {
        name: CaseName("rs_paths_are_recognized_and_other_paths_are_not"),
        word: Word::Succeeds,
        input: || Given::Recognition,
        expect: Expect::Value("reads,declines,declines"),
    },
    Case {
        name: CaseName("a_selected_recognizer_can_decline_a_rust_path"),
        word: Word::Succeeds,
        input: || Given::SelectedRecognition,
        expect: Expect::Value("declines"),
    },
    Case {
        name: CaseName("selected_file_view_reaches_direct_and_nested_readers"),
        word: Word::Succeeds,
        input: || Given::SelectedView,
        expect: Expect::Value("observed"),
    },
    Case {
        name: CaseName("token_link_and_annotation_evaluation_are_absent_not_yet_read"),
        word: Word::Succeeds,
        input: || Given::CoverageAbsent,
        expect: Expect::Value("absent,absent"),
    },
    Case {
        name: CaseName("shape_preparation_runs_only_for_expression_shape"),
        word: Word::Succeeds,
        input: || Given::ShapeDemand,
        expect: Expect::Value("ok"),
    },
    Case {
        name: CaseName("demand_columns_fills_all_columns_and_answers_asked"),
        word: Word::Succeeds,
        input: || Given::DemandColumns,
        expect: Expect::Value("asked,4,1"),
    },
    Case {
        name: CaseName("demand_exists_answers_asked"),
        word: Word::Succeeds,
        input: || Given::DemandExists,
        expect: Expect::Value("asked,4,1"),
    },
    Case {
        name: CaseName("an_unknown_named_relation_returns_unsupported"),
        word: Word::Succeeds,
        input: || Given::UnsupportedNamed,
        expect: Expect::Value("unsupported"),
    },
    Case {
        name: CaseName("a_named_relation_with_mismatched_columns_returns_unsupported"),
        word: Word::Succeeds,
        input: || Given::MismatchedNamedColumns,
        expect: Expect::Value("unsupported"),
    },
    Case {
        name: CaseName("walk_accepts_named_path"),
        word: Word::Succeeds,
        input: || Given::WalkAcceptsNamed,
        expect: Expect::Value("walked"),
    },
    Case {
        name: CaseName("a_failing_syntax_port_propagates_library_error"),
        word: Word::Refuses,
        input: || Given::LibraryError,
        expect: Expect::Refusal(|err| cases::selects(Matched(matches!(err, WalkError::Library)))),
    },
    Case {
        name: CaseName("a_failing_syntax_port_still_closes_the_walk_syntax_span"),
        word: Word::Succeeds,
        input: || Given::ErrorClosesSpan,
        expect: Expect::Value("balanced"),
    },
    Case {
        name: CaseName("source_words_declared_columns_present_in_token_words"),
        word: Word::Succeeds,
        input: || Given::SourceWordsDeclaredColumns,
        expect: Expect::Value("ok"),
    },
];

/// Runs `spells` for a concrete `Fillers` implementation.
fn spells_for<W>(walk: &W, kind: KindBits) -> TextCarriage
where
    W: WalkProviderServicePort<Instruments = QuietKit> + Fillers,
{
    walk.spells(kind)
}

/// Runs `coverage` for a concrete `Fillers` implementation.
fn coverage_for<W>(walk: &W, relation: Relation) -> Coverage
where
    W: WalkProviderServicePort<Instruments = QuietKit> + Fillers,
{
    walk.coverage(relation)
}

/// Reads `KIND_COUNT` for a concrete `WalkProviderServicePort`.
fn kind_count_of<W>(_: &W) -> usize
where
    W: WalkProviderServicePort,
{
    usize::from(W::KIND_COUNT)
}

/// Probes an unsupported named relation request against `instance`.
fn probe_unsupported_named<W>(
    instance: &W,
    unknown: FileRelation,
) -> Result<&'static str, WalkError>
where
    W: WalkProviderServicePort<Instruments = QuietKit>,
{
    let request = WalkRequest {
        path: SourcePath::from("sample.rs"),
        file: FileId::from(0_u32),
        source: ByteSlice::from(b"fn f() {}".as_slice()),
        fields: FieldRequest::Wanted,
        fills: FillDemand::Unwanted,
    };
    let mut scratch = instance.parser_scratch();
    let mut file_tree = FileTrees::empty(&ryo_provider_fixtures::trees(QuietKit));
    let tree = TreeRead::writer(&mut file_tree, Count(syntax_types::kinds().count()));
    let mut visitor = UnsupportedNamedVisitor {
        worker: instance,
        unknown,
        unsupported: Flag::Lowered,
    };
    W::UseCase::from((instance, tree, &mut scratch, &mut visitor)).walk(request)?;
    if visitor.unsupported == Flag::Raised {
        Ok("unsupported")
    } else {
        Ok("unexpected")
    }
}

/// Classifies a `FillSummary` into a static label without heap leaking.
fn classify_fill(summary: &FillSummary) -> &'static str {
    match (
        &summary.answer,
        usize::from(summary.columns),
        usize::from(summary.rows),
    ) {
        (Fill::Written(FillExtent::Asked), 4, 1) => "asked,4,1",
        _ => "unexpected",
    }
}

/// Verifies that the linked walk wrapper accepts `LanguageNaming::Named` on Rust files.
fn probe_accepts_named() -> Result<&'static str, WalkError> {
    let linked = contracts::linked().map_err(|_err| WalkError::Library)?;
    let mut reader = linked.as_ref().walk.as_ref().open();
    let (_file_tree, mut symbols) = (
        FileTrees::empty(&ryo_provider_fixtures::trees(QuietKit)),
        Symbols::default(),
    );
    let mut visited = false;
    reader.visit(
        VisitRequest {
            request: WalkRequest {
                path: SourcePath::from("sample.rs"),
                file: FileId::from(0_u32),
                source: ByteSlice::from(b"fn f() {}".as_slice()),
                fields: FieldRequest::Wanted,
                fills: FillDemand::Unwanted,
            },
            naming: LanguageNaming::Named,
            notes: NoteRequest::Unwanted,
            words: WordRequest::Unwanted,
        },
        &mut symbols,
        &mut |_, _| {
            visited = true;
        },
    )?;
    if visited {
        Ok("walked")
    } else {
        Ok("unexpected")
    }
}

/// Verifies a failing syntax port still closes its `rust.walk.syntax` instrument span.
fn probe_error_closes_span() -> &'static str {
    let kit = CountingKit {
        point: Some("rust.walk.syntax".into()),
        ..CountingKit::default()
    };
    let bad = fixtures::failing_walk_with(kit.clone());
    let storage = CountingKit::default();
    let result = FillProbe::new(
        &bad,
        storage.clone(),
        FileTrees::empty(&ryo_provider_fixtures::trees(storage.clone())),
    )
    .fill(
        SourcePath::from("sample.rs"),
        ByteSlice::from(b"fn f() {}".as_slice()),
        Relation::Function,
        fixtures::all_columns(Count::from(4_usize)),
    );
    let enters = kit.enters.load(Ordering::Relaxed);
    let leaves = kit.leaves.load(Ordering::Relaxed);
    if matches!(result, Err(WalkError::Library))
        && enters == 1
        && leaves == 1
        && storage.enters.load(Ordering::Relaxed) == 1
        && storage.leaves.load(Ordering::Relaxed) == 1
    {
        "balanced"
    } else {
        "unbalanced"
    }
}

/// Checks the public fill answer and the nested production instrumentation together.
fn probe_demand_columns() -> Result<&'static str, WalkError> {
    for point in [
        "rust.walk.syntax",
        "rust.walk.tree",
        "ryo_rust::domain::fields::service::FieldClassifier.classify",
        "ryo_rust::outbound::syntax::adapters::ra_ap_syntax::adapter::SyntaxRaApSyntaxAdapter.read",
        "ryo_rust::inbound::use_cases::walk::readers::fills::service::function",
        "ryo_rust::domain::file_view::service::FileViewService.fill_relation",
        "ryo_rust::domain::relations::collections::relations::function::item::FunctionItem.fill",
    ] {
        let kit = CountingKit {
            point: Some(point.into()),
            ..CountingKit::default()
        };
        let summary = FillProbe::new(
            &contracts::walk_with(kit.clone()),
            kit.clone(),
            FileTrees::empty(&ryo_provider_fixtures::trees(kit.clone())),
        )
        .fill(
            SourcePath::from("sample.rs"),
            ByteSlice::from(b"fn alpha() {}".as_slice()),
            Relation::Function,
            fixtures::all_columns(Count::from(4_usize)),
        )?;
        assert_eq!(kit.enters.load(Ordering::Relaxed), 1, "enter {point}");
        assert_eq!(kit.leaves.load(Ordering::Relaxed), 1, "leave {point}");
        if point == "rust.walk.tree" {
            // The function fixture has six nodes and eight tokens.
            assert_eq!(kit.elements.load(Ordering::Relaxed), 14);
        }
        assert_eq!(classify_fill(&summary), "asked,4,1");
    }
    Ok("asked,4,1")
}

/// A non-shape fill leaves the lazy index untouched. A shape fill prepares one index for all rows.
fn probe_shape_demand() -> Result<&'static str, WalkError> {
    for point in [
        "ryo_rust::domain::file_view::service::FileViewService.fill_relation",
        "ryo_rust::domain::relations::collections::relations::expression_shape::item::ExpressionShapeItem.fill",
        "ryo_rust::domain::rust_shapes::service::RustShapesService.prepare",
    ] {
        let kit = CountingKit {
            point: Some(point.into()),
            ..CountingKit::default()
        };
        let summary = FillProbe::new(
            &contracts::walk_with(kit.clone()),
            kit.clone(),
            FileTrees::empty(&ryo_provider_fixtures::trees(kit.clone())),
        )
        .fill(
            SourcePath::from("sample.rs"),
            ByteSlice::from(
                include_bytes!("../../../../tests/fixtures/relations/syntax_error/input.rs")
                    .as_slice(),
            ),
            Relation::ExpressionShape,
            fixtures::all_columns(Count::from(4_usize)),
        )?;
        assert!(summary.partial, "{:?}", summary.answer);
        assert_eq!(kit.enters.load(Ordering::Relaxed), 1, "enter {point}");
        assert_eq!(kit.leaves.load(Ordering::Relaxed), 1, "leave {point}");
    }
    let kit = CountingKit {
        point: Some("ryo_rust::domain::rust_shapes::service::RustShapesService.prepare".into()),
        ..CountingKit::default()
    };
    let instance_with_probe = contracts::walk_with(kit.clone());
    for (relation, calls, rows) in [
        (Relation::Function, 0_usize, 1_usize),
        (Relation::ExpressionShape, 1, 34),
    ] {
        let answer = FillProbe::new(
            &instance_with_probe,
            kit.clone(),
            FileTrees::empty(&ryo_provider_fixtures::trees(kit.clone())),
        )
        .fill(
            SourcePath::from("sample.rs"),
            ByteSlice::from(
                include_bytes!("../../../../tests/fixtures/relations/expression_shape/input.rs")
                    .as_slice(),
            ),
            relation,
            fixtures::all_columns(Count::from(4_usize)),
        )?;
        assert_eq!(answer.answer, Fill::Written(FillExtent::Asked));
        assert_eq!(usize::from(answer.rows), rows);
        assert_eq!(kit.enters.load(Ordering::Relaxed), calls);
        assert_eq!(kit.leaves.load(Ordering::Relaxed), calls);
    }
    Ok("ok")
}

/// Count file access independently of the worker's instrumentation.
#[derive(Clone)]
struct ObservedView<V> {
    /// Production traversal to which this test delegates.
    view: V,
    /// Visits of unexpanded syntax.
    own: Arc<AtomicUsize>,
    /// Visits including adopted expansions.
    expanded: Arc<AtomicUsize>,
    /// Reads of the special group member that binds the enclosing module.
    self_reads: Arc<AtomicUsize>,
    /// Derived spellings interned by nested readers.
    derived: Arc<AtomicUsize>,
    /// Conversions of source text into row cells.
    cells: Arc<AtomicUsize>,
    /// Completed file resets through this view.
    resets: Arc<AtomicUsize>,
}

impl<V> From<V> for ObservedView<V> {
    fn from(view: V) -> Self {
        Self {
            view,
            own: Arc::default(),
            expanded: Arc::default(),
            cells: Arc::default(),
            resets: Arc::default(),
            derived: Arc::default(),
            self_reads: Arc::default(),
        }
    }
}

impl<V: FileViewServicePort> FileViewServicePort for ObservedView<V> {
    fn clear_symbols(&self, symbols: &mut Names) {
        let _previous = self.resets.fetch_add(1, Ordering::Relaxed);
        self.view.clear_symbols(symbols);
    }

    fn split<'a>(&self, file: &'a mut RustFile<'_>) -> FileParts<'a> {
        self.view.split(file)
    }

    fn visited(&self, elements: &FileColumns, scope: VisitScope) -> impl Iterator<Item = Position> {
        let seen = match scope {
            VisitScope::OwnOnly => &self.own,
            VisitScope::WithExpansions => &self.expanded,
        };
        let _previous = seen.fetch_add(1, Ordering::Relaxed);
        self.view.visited(elements, scope)
    }

    fn derived(&self, names: &mut Names, text: NameText<'_>) -> RustSpelling {
        let _previous = self.derived.fetch_add(1, Ordering::Relaxed);
        self.view.derived(names, text)
    }
    fn word(&self, words: &mut Dictionary, text: NameText<'_>) -> Symbol {
        let _previous = self.cells.fetch_add(1, Ordering::Relaxed);
        self.view.word(words, text)
    }
    /// Read source or derived spelling from this worker's symbol table.
    fn text_of<'a>(
        &self,
        symbols: &'a Names,
        source: ByteSlice<'a>,
        value: RustSpelling,
    ) -> SymbolText<'a> {
        let spelling = self.view.text_of(symbols, source, value);
        if matches!(spelling,SymbolText::Text(name) if <&str>::from(name) == "self") {
            let _previous = self.self_reads.fetch_add(1, Ordering::Relaxed);
        }
        spelling
    }

    fn cell(
        &self,
        value: RustSpelling,
        symbols: &Names,
        source: ByteSlice<'_>,
        words: &mut Dictionary,
    ) -> Symbol {
        let _previous = self.cells.fetch_add(1, Ordering::Relaxed);
        self.view.cell(value, symbols, source, words)
    }

    fn fill_relation<'a>(
        &'a self,
        file: &'a mut RustFile<'_>,
    ) -> impl RelationScopeServicePort<'a> + 'a {
        self.view.fill_relation(file)
    }
}

/// Simulate a parser that could not recover function names.
#[derive(Clone, Copy)]
struct WithoutFunctionNames<S>(S);

impl<S: ScopesServicePort> ScopesServicePort for WithoutFunctionNames<S> {
    fn scope_rows(&self, file: &mut FileParts<'_>) -> impl Iterator<Item = ScopeRow> {
        let tree = file.tree;
        let cells = ryo_provider_fixtures::cells(QuietKit);
        self.0.scope_rows(file).filter(move |row| {
            self.is_nameless_function(&tree, cells.node_position(row.child)) == Namelessness::Named
        })
    }
    fn function_rows(
        &self,
        file: &mut FileParts<'_>,
        words: &mut Dictionary,
    ) -> impl Iterator<Item = FunctionRow> {
        self.0.function_rows(file, words)
    }

    fn enclosing_function(&self, tree: &RustTree<'_>, at: Position) -> EnclosingFunction {
        self.0.enclosing_function(tree, at)
    }

    fn enclosing_scope(&self, tree: &RustTree<'_>, at: Position) -> Position {
        self.0.enclosing_scope(tree, at)
    }

    fn owner(&self, tree: &RustTree<'_>, at: Position) -> NodeId {
        self.0.owner(tree, at)
    }

    fn is_nameless_function(&self, tree: &RustTree<'_>, at: Position) -> Namelessness {
        if contracts::navigation(QuietKit).kind(tree, at) == Kind::Node(Node::Fn) {
            Namelessness::Nameless
        } else {
            Namelessness::Named
        }
    }
}

/// Exercise nested writers through the same worker.
fn probe_selected_view() -> Result<&'static str, WalkError> {
    let trees = ryo_provider_fixtures::trees(QuietKit);

    let dictionaries = ryo_provider_fixtures::dictionaries(QuietKit);
    let selected = ObservedView::from(contracts::file_view(
        QuietKit,
        dictionaries,
        contracts::columns(QuietKit),
    ));
    let worker = contracts::build_worker(
        QuietKit,
        RustLanguageInputs {
            lookup: trees.lookup().clone(),
            language: crate::domain::language::factory::new(QuietKit),
        },
        selected.clone(),
        contracts::columns(QuietKit),
        ryo_provider_fixtures::cells(QuietKit),
        WithoutFunctionNames(crate::domain::scopes::factory::new(
            QuietKit,
            selected.clone(),
            contracts::columns(QuietKit),
            ryo_provider_fixtures::cells(QuietKit),
            contracts::navigation(QuietKit),
        )),
        ryo_language::author::concepts::decoded::factory::new(QuietKit),
    );
    let ordinary = contracts::walk();
    for (relation, columns, [own, expanded, cells, derived]) in [
        (
            Relation::Comment,
            Comment::TYPED_COLUMNS.len(),
            [1, 0, 1, 0],
        ),
        (
            Relation::Function,
            Function::TYPED_COLUMNS.len(),
            [1, 0, 1, 0],
        ),
        (
            Relation::NumericLiteral,
            NumericLiteral::TYPED_COLUMNS.len(),
            [0, 1, 2, 0],
        ),
    ] {
        let path = SourcePath::from("sample.rs");
        let source = ByteSlice::from(b"// heading\nfn sample() { let n = 123; }".as_slice());
        let expected = FillProbe::new(&ordinary, QuietKit, trees.empty()).fill(
            path,
            source,
            relation,
            fixtures::all_columns(Count::from(columns)),
        )?;
        let actual = FillProbe::new(&worker, QuietKit, trees.empty()).fill(
            path,
            source,
            relation,
            fixtures::all_columns(Count::from(columns)),
        )?;
        for answer in [expected, actual] {
            assert_eq!(answer.answer, Fill::Written(FillExtent::Asked));
            assert_eq!(usize::from(answer.rows), 1);
            assert_eq!(usize::from(answer.columns), columns);
        }
        assert_eq!(selected.derived.swap(0, Ordering::Relaxed), derived);
        assert_eq!(selected.own.swap(0, Ordering::Relaxed), own);
        assert_eq!(selected.expanded.swap(0, Ordering::Relaxed), expanded);
        assert_eq!(selected.cells.swap(0, Ordering::Relaxed), cells);
    }
    let path = SourcePath::from("sample.rs");
    let invalid = include_str!("../../../../tests/fixtures/relations/syntax_error/input.rs");
    let shown = "syntax_error/input.rs";
    let diagnostics = crate::fixtures::relation_fixture("syntax_error").rows;
    assert_eq!(
        FillProbe::new(&worker, QuietKit, trees.empty())
            .read::<ryo_language::SyntaxError>(shown, invalid),
        diagnostics
    );
    assert_eq!(selected.own.load(Ordering::Relaxed), 1);
    assert_eq!(selected.cells.load(Ordering::Relaxed), 12);
    assert_eq!(selected.derived.load(Ordering::Relaxed), 0);
    let source = ByteSlice::from(b"fn sample() {}".as_slice());
    let columns = Count::from(Scope::TYPED_COLUMNS.len());
    let expected = FillProbe::new(&ordinary, QuietKit, trees.empty()).fill(
        path,
        source,
        Relation::Scope,
        fixtures::all_columns(columns),
    )?;
    let actual = FillProbe::new(&worker, QuietKit, trees.empty()).fill(
        path,
        source,
        Relation::Scope,
        fixtures::all_columns(columns),
    )?;
    assert_eq!(actual.answer, Fill::Written(FillExtent::Asked));
    assert_eq!(usize::from(expected.rows), 2);
    assert_eq!(usize::from(actual.rows), 1);
    Ok("observed")
}

fn probe_library_error() -> Result<&'static str, WalkError> {
    let bad = fixtures::failing_walk();
    drop(
        FillProbe::new(
            &bad,
            QuietKit,
            FileTrees::empty(&ryo_provider_fixtures::trees(QuietKit)),
        )
        .fill(
            SourcePath::from("sample.rs"),
            ByteSlice::from(b"fn f() {}".as_slice()),
            Relation::Function,
            fixtures::all_columns(Count::from(4_usize)),
        )?,
    );
    Ok("unexpected")
}

/// Executes one `walk` behavioral scenario.
fn subject(given: Given) -> Result<&'static str, WalkError> {
    let instance = contracts::walk();
    match given {
        Given::Expressions => Ok(expression_structure_and_effects()),
        Given::Levels => Ok(warnings_only_controls_warning_levels()),
        Given::KindCount => {
            if kind_count_of(&instance) == 326 && syntax_types::kinds().count() == 326 {
                Ok("326")
            } else {
                Ok("mismatch")
            }
        }
        Given::Spells => {
            let ident = spells_for(
                &instance,
                syntax_types::kind_bits(Kind::Token(Token::Ident)),
            );
            let err = spells_for(
                &instance,
                syntax_types::kind_bits(Kind::Token(Token::Error)),
            );
            let label = match (ident, err) {
                (TextCarriage::Carries, TextCarriage::Omitted) => "carries,omitted",
                _ => "unexpected",
            };
            Ok(label)
        }
        Given::Recognition => {
            let rs = instance.recognizes(SourcePath::from("src/lib.rs"));
            let py = instance.recognizes(SourcePath::from("app.py"));
            let txt = instance.recognizes(SourcePath::from("README.md"));
            let label = match (rs, py, txt) {
                (Recognition::Reads, Recognition::Declines, Recognition::Declines) => {
                    "reads,declines,declines"
                }
                _ => "unexpected",
            };
            Ok(label)
        }
        Given::SelectedRecognition => Ok(
            match fixtures::declining_walk().recognizes(SourcePath::from("src/lib.rs")) {
                Recognition::Declines => "declines",
                Recognition::Reads => "reads",
            },
        ),
        Given::CoverageAbsent => {
            let token_link = coverage_for(&instance, Relation::TokenLink);
            let eval = coverage_for(&instance, Relation::AnnotationEvaluation);
            let label = match (token_link, eval) {
                (
                    Coverage::Absent(AbsenceCause::NotYetRead),
                    Coverage::Absent(AbsenceCause::NotYetRead),
                ) => "absent,absent",
                _ => "unexpected",
            };
            Ok(label)
        }
        Given::SelectedView => probe_selected_view(),
        Given::ShapeDemand => probe_shape_demand(),
        Given::DemandColumns => probe_demand_columns(),
        Given::DemandExists => {
            let summary = FillProbe::new(
                &instance,
                QuietKit,
                FileTrees::empty(&ryo_provider_fixtures::trees(QuietKit)),
            )
            .fill(
                SourcePath::from("sample.rs"),
                ByteSlice::from(b"fn alpha() {}".as_slice()),
                Relation::Function,
                Demand::Exists,
            )?;
            Ok(classify_fill(&summary))
        }
        Given::UnsupportedNamed => probe_unsupported_named(
            &instance,
            FileRelation {
                name: NameRef::literal("not-a-rust-relation"),
                columns: &[],
            },
        ),
        Given::MismatchedNamedColumns => probe_unsupported_named(
            &instance,
            FileRelation {
                name: MENTION.name,
                columns: &[],
            },
        ),
        Given::WalkAcceptsNamed => probe_accepts_named(),
        Given::LibraryError => probe_library_error(),
        Given::ErrorClosesSpan => Ok(probe_error_closes_span()),
        Given::SourceWordsDeclaredColumns => {
            check_source_words_declared_columns();
            Ok("ok")
        }
    }
}

#[test]
fn succeeds() {
    literal_rows_keep_preorder_and_repaired_values_before_sorting();
    check_path_readers();
    check_numeric_decoder();
    cases::run(CASES, Word::Succeeds, subject);
}

#[test]
fn refuses() {
    cases::run(CASES, Word::Refuses, subject);
}

fn verify_rust_declared_columns<W>(
    facts: &mut impl FileFactsServicePort,
    file: &mut NumberedFile<'_>,
    syms: &Symbols,
    src_bytes: ByteSlice<'_>,
    walk: &W,
    columns: &[DeclaredColumn],
) -> usize
where
    W: WalkEngineServicePort,
{
    let mut token_words: HashSet<String> = HashSet::new();
    for &sym in file.words {
        if sym != Symbol::NO_SYMBOL
            && let SymbolText::Text(name) =
                crate::lib_test::wiring::table(QuietKit).text_of(syms, src_bytes, sym)
        {
            let _inserted = token_words.insert(<&str>::from(name).to_owned());
        }
    }
    let mut checked_rows = 0_usize;
    for decl in columns {
        let rel = ryo_provider_fixtures::catalog(QuietKit)
            .all()
            .iter()
            .copied()
            .find(|&candidate| {
                ryo_provider_fixtures::catalog(QuietKit).name(candidate) == decl.relation
            })
            .expect("unknown declared relation");
        let col_idx = ryo_provider_fixtures::catalog(QuietKit)
            .columns(rel)
            .iter()
            .position(|&col| {
                ryo_provider_fixtures::catalog(QuietKit).column_name(col) == decl.column
            })
            .expect("declared column must exist in relation");
        let width = ryo_provider_fixtures::catalog(QuietKit).kinds(rel).len();
        let cols: Box<[ColumnNumber]> = (0..width)
            .map(|idx| ColumnNumber::from(u32::try_from(idx).unwrap_or(u32::MAX)))
            .collect();
        let demand = Demand::Columns(ColumnSet(cols));
        let mut sink = ColumnSink::default();
        let answer = fixtures::bind_sink(facts, &mut sink).fill(rel, &demand, file.fact_words);
        assert!(
            matches!(answer, FactAnswer::Answered(_)),
            "declared relation {rel:?} must answer"
        );
        let Some(col_cells) = sink.columns.get(col_idx) else {
            continue;
        };
        for &cell in col_cells {
            let Ok(id_u32) = u32::try_from(cell) else {
                continue;
            };
            let id = TextId::from(id_u32);
            let bytes: &[u8] = TextBytes::from(&file.fact_words[id]).into();
            if Lookup::find(
                &ryo_provider_fixtures::dictionaries(QuietKit),
                &*file.fact_words,
                TextBytes::from(&file.fact_words[id]),
            ) != TextLookup::Found(id)
            {
                continue;
            }
            let Ok(raw) = core::str::from_utf8(bytes) else {
                continue;
            };
            let spelling = match decl.spelling {
                WordSpelling::Whole => raw,
                WordSpelling::LastSegment(sep) => raw.rsplit(char::from(sep)).next().unwrap_or(raw),
            };
            let mut form = [WordForm::NotIdentifier];
            walk.classify_source_words(&[NameText::from(spelling)], &mut form);
            if form[0] == WordForm::Identifier {
                checked_rows += 1;
                assert!(
                    token_words.contains(spelling),
                    "Rust SourceWords violation: {rel:?}.{:?} emitted {raw:?} -> {spelling:?}, missing from token_words",
                    decl.column
                );
            }
        }
    }
    checked_rows
}

fn check_source_words_declared_columns() {
    let linked = contracts::linked().expect("link rust");
    let SourceWords::Declared { columns } = linked.as_ref().walk.as_ref().source_words() else {
        panic!("Rust must declare SourceWords::Declared");
    };
    assert!(!columns.is_empty(), "Rust must declare source-word columns");
    let mut forms = [WordForm::NotIdentifier, WordForm::Identifier];
    linked.as_ref().walk.as_ref().classify_source_words(
        &[NameText::from("holder"), NameText::from("fn")],
        &mut forms,
    );
    assert_eq!(forms, [WordForm::Identifier, WordForm::NotIdentifier]);

    let source = concat!(
        "use std::collections::HashMap as Map;\n",
        "use std::fmt::{self, Debug};\n",
        "#[cfg(test)]\n",
        "#[allow(clippy::unwrap_used)]\n",
        "trait MyTrait: Debug {}\n",
        "struct Holder(u32);\n",
        "impl MyTrait for Holder {}\n",
        "impl Holder {\n",
        "    fn r#type(&self, item: Map<String, Holder>) {\n",
        "        let s = \"hello\\nworld\";\n",
        "        let r = r#\"raw_ident\"#;\n",
        "        std::mem::drop((item, s, r));\n",
        "        self.0.to_string();\n",
        "    }\n",
        "}\n",
    );
    let mut reader = linked.as_ref().walk.as_ref().open();
    let mut symbols = Symbols::default();
    let src_bytes = ByteSlice::from(source.as_bytes());
    let mut check = WordCheck {
        src_bytes,
        walk: linked.as_ref().walk.as_ref(),
        columns,
        checked_rows: 0,
    };
    visit(
        &mut reader,
        &mut check,
        VisitRequest {
            request: WalkRequest {
                path: SourcePath::from("contract.rs"),
                file: FileId::from(0_u32),
                source: src_bytes,
                fields: FieldRequest::Wanted,
                fills: FillDemand::Unwanted,
            },
            naming: LanguageNaming::Detected,
            notes: NoteRequest::Unwanted,
            words: WordRequest::Wanted,
        },
        &mut symbols,
    )
    .expect("visit contract.rs");
    assert!(
        check.checked_rows > 0,
        "contract test must verify emitted identifier rows"
    );
}

/// An alternate view sees the same decoded paths and the root kit records the stream.
fn check_path_readers() {
    let kit = CountingKit {
        point: Some("ryo_rust::domain::references::service::ReferenceWriter.reference_rows".into()),
        ..CountingKit::default()
    };
    let selected = ObservedView::from(contracts::file_view(
        kit.clone(),
        ryo_provider_fixtures::dictionaries(kit.clone()),
        contracts::columns(kit.clone()),
    ));
    let worker = contracts::build_worker(
        kit.clone(),
        RustLanguageInputs {
            lookup: FileTrees::lookup(&ryo_provider_fixtures::trees(kit.clone())).clone(),
            language: crate::domain::language::factory::new(kit.clone()),
        },
        selected.clone(),
        contracts::columns(kit.clone()),
        ryo_provider_fixtures::cells(kit.clone()),
        contracts::scopes(kit.clone()),
        crate::lib_test::wiring::roles(
            kit.clone(),
            ryo_language::author::concepts::keys::factory::new(kit.clone()),
        )
        .decoded,
    );
    let source = include_str!("../../../../tests/fixtures/relations/reference/input.rs");
    let expected = crate::fixtures::relation_fixture("reference").rows;
    assert_eq!(
        FillProbe::new(
            &worker,
            kit.clone(),
            FileTrees::empty(&ryo_provider_fixtures::trees(kit.clone()))
        )
        .read::<ryo_language::Reference>("reference/input.rs", source),
        expected
    );
    assert_eq!(selected.resets.load(Ordering::Relaxed), 1);
    assert_eq!(selected.expanded.load(Ordering::Relaxed), 1);
    assert_eq!(selected.cells.swap(0, Ordering::Relaxed), expected.len());
    assert_eq!(kit.enters.load(Ordering::Relaxed), 1);
    assert_eq!(kit.leaves.load(Ordering::Relaxed), 1);
    let inherits = include_str!("../../../../tests/fixtures/relations/inherits/input.rs");
    let bounds = crate::fixtures::relation_fixture("inherits").rows;
    assert_eq!(
        FillProbe::new(
            &worker,
            kit.clone(),
            FileTrees::empty(&ryo_provider_fixtures::trees(kit.clone()))
        )
        .read::<ryo_language::Inherits>("inherits/input.rs", inherits),
        bounds
    );
    assert_eq!(selected.cells.swap(0, Ordering::Relaxed), bounds.len());
    assert_eq!(selected.own.swap(0, Ordering::Relaxed), 1);
    assert_eq!(selected.derived.load(Ordering::Relaxed), 0);

    let imports = include_str!("../../../../tests/fixtures/relations/static_import/input.rs");
    let bindings = crate::fixtures::relation_fixture("static_import").rows;
    assert_eq!(selected.self_reads.load(Ordering::Relaxed), 0);
    assert_eq!(
        FillProbe::new(
            &worker,
            kit.clone(),
            FileTrees::empty(&ryo_provider_fixtures::trees(kit))
        )
        .read::<ryo_language::StaticImport>("static_import/input.rs", imports),
        bindings
    );
    // One group member spells self and one glob needs a derived star.
    assert_eq!(selected.self_reads.load(Ordering::Relaxed), 1);
    assert_eq!(selected.derived.load(Ordering::Relaxed), 1);
    // A single visit translates each local binding and its full target.
    assert_eq!(selected.cells.load(Ordering::Relaxed), 2 * bindings.len());
    assert_eq!(selected.own.load(Ordering::Relaxed), 1);
}

/// One worker choice controls both the parser's spelling and the reader's exactness.
fn check_numeric_decoder() {
    let decoder = RewrittenNumber {
        decoder: ryo_language::author::concepts::decoded::factory::new(QuietKit),
        writes: Arc::default(),
        checks: Arc::default(),
    };
    let worker = contracts::build_worker(
        QuietKit,
        RustLanguageInputs {
            lookup: FileTrees::lookup(&ryo_provider_fixtures::trees(QuietKit)).clone(),
            language: crate::domain::language::factory::new(QuietKit),
        },
        contracts::file_view(
            QuietKit,
            ryo_provider_fixtures::dictionaries(QuietKit),
            contracts::columns(QuietKit),
        ),
        Selected(contracts::columns(QuietKit), Change::Text(Arc::default())),
        ryo_provider_fixtures::cells(QuietKit),
        contracts::scopes(QuietKit),
        decoder.clone(),
    );
    let source = "fn f(){let n=(0xff_u16,1_0.5f64);}";
    let ordinary = FillProbe::new(
        &contracts::walk(),
        QuietKit,
        FileTrees::empty(&ryo_provider_fixtures::trees(QuietKit)),
    )
    .read::<NumericLiteral>("n.rs", source);
    let selected = FillProbe::new(
        &worker,
        QuietKit,
        FileTrees::empty(&ryo_provider_fixtures::trees(QuietKit)),
    )
    .read::<NumericLiteral>("n.rs", source);
    assert_eq!(decoder.writes.load(Ordering::Relaxed), 1);
    assert_eq!(decoder.checks.load(Ordering::Relaxed), 1);
    let [integer, float] = ordinary.as_slice() else {
        panic!("two numeric literals")
    };
    assert_eq!(
        integer[1..4],
        [
            Cell::Name("integer".into()),
            Cell::Name("255".into()),
            Cell::Flag(true)
        ]
    );
    assert_eq!(
        float[1..4],
        [
            Cell::Name("float".into()),
            Cell::Name("10.5".into()),
            Cell::Flag(true)
        ]
    );
    let mut expected = ordinary;
    expected[1][2] = Cell::Name("10.500".into());
    expected[1][3] = Cell::Flag(false);
    assert_eq!(selected, expected);
    let text = r#"fn f() { let s = "source.rs"; }"#;
    let strings = FillProbe::new(
        &worker,
        QuietKit,
        FileTrees::empty(&ryo_provider_fixtures::trees(QuietKit)),
    )
    .read::<StringLiteral>("s.rs", text);
    assert_eq!(strings.len(), 1);
    assert_eq!(strings[0][2], Cell::Name("selected.rs".into()));
}

/// Check every declared source column during the numbered borrow.
struct WordCheck<'a, W> {
    src_bytes: ByteSlice<'a>,
    walk: &'a W,
    columns: &'a [DeclaredColumn],
    checked_rows: usize,
}
struct WordSession<'a, 'b, W, F>(&'a mut WordCheck<'b, W>, &'a mut F);
impl<'b, W> NumberedConsumerServicePort for WordCheck<'b, W>
where
    W: WalkEngineServicePort,
{
    type Session<'a, F: FileFactsServicePort + 'a>
        = WordSession<'a, 'b, W, F>
    where
        Self: 'a;
}
impl<'a, 'b, W, F> From<(&'a mut WordCheck<'b, W>, &'a mut F)> for WordSession<'a, 'b, W, F> {
    fn from((check, facts): (&'a mut WordCheck<'b, W>, &'a mut F)) -> Self {
        Self(check, facts)
    }
}
impl<W, F> ConsumeServicePort for WordSession<'_, '_, W, F>
where
    W: WalkEngineServicePort,
    F: FileFactsServicePort,
{
    fn consume(self, mut file: NumberedFile<'_>, symbols: &mut Symbols) {
        let Self(check, facts) = self;
        check.checked_rows += verify_rust_declared_columns(
            facts,
            &mut file,
            symbols,
            check.src_bytes,
            check.walk,
            check.columns,
        );
    }
}
fn visit<R, W>(
    reader: &mut R,
    check: &mut WordCheck<'_, W>,
    request: VisitRequest<'_>,
    symbols: &mut Symbols,
) -> Result<(), WalkError>
where
    R: NumberedReaderServicePort,
    W: WalkEngineServicePort,
{
    R::Session::from((reader, check)).visit(request, symbols)
}

fn literal_rows_keep_preorder_and_repaired_values_before_sorting() {
    let worker = contracts::walk();
    let source = b"extern \"C\" fn f() { let s = \"x\"; } #[path = \"m\xff.rs\"] mod m; fn g(){call!(\"a\xfe\xff\\nb\");}";
    let result = FillProbe::new(
        &worker,
        QuietKit,
        ryo_provider_fixtures::trees(QuietKit).empty(),
    )
    .fill(
        SourcePath::from("mixed.rs"),
        ByteSlice::from(source.as_slice()),
        Relation::StringLiteral,
        fixtures::all_columns(Count::from(StringLiteral::TYPED_COLUMNS.len())),
    )
    .expect("string facts");
    let values = result
        .values
        .iter()
        .map(|row| {
            let id = TextId::from(u32::try_from(row[2]).expect("dictionary id"));
            <&[u8]>::from(TextBytes::from(&result.lookup[id]))
        })
        .collect::<Vec<_>>();
    assert_eq!(
        values,
        [b"C".as_slice(), b"x", b"m\x01.rs", b"a\x01\x01\nb"]
    );
    let attributed = FillProbe::new(
        &worker,
        QuietKit,
        ryo_provider_fixtures::trees(QuietKit).empty(),
    )
    .fill(
        SourcePath::from("attributed.rs"),
        ByteSlice::from(
            b"fn f() { foo(#[cfg(unix)] 1.5, #[cfg(unix)] 0.1234567890123456789); }".as_slice(),
        ),
        Relation::NumericLiteral,
        fixtures::all_columns(Count::from(6_usize)),
    )
    .expect("numeric facts");
    let exact = attributed
        .values
        .iter()
        .map(|row| row[3])
        .collect::<Vec<_>>();
    assert_eq!(exact, [1, 0]);
}

/// Extract a single expression fact through `SyntaxTreeProviderServicePort` (`ra_tree`).
fn probe_rust_expr_fact(text: &str, property: SyntaxProperty) -> SyntaxValue {
    struct ExprProbe {
        property: SyntaxProperty,
        target_start: u32,
        target_end: u32,
        value: SyntaxValue,
    }
    struct ExprWalk<'a, T>(&'a mut ExprProbe, &'a T);
    impl TreeConsumerServicePort for ExprProbe {
        fn finish_unreported(&mut self) {}
        type Walk<'a, T: SyntaxTreeServicePort + 'a>
            = ExprWalk<'a, T>
        where
            Self: 'a;
    }
    impl<'a, T: SyntaxTreeServicePort> From<(&'a mut ExprProbe, &'a T)> for ExprWalk<'a, T> {
        fn from((probe, tree): (&'a mut ExprProbe, &'a T)) -> Self {
            Self(probe, tree)
        }
    }
    impl<T: SyntaxTreeServicePort> TreeWalkServicePort for ExprWalk<'_, T> {
        fn run(&mut self) -> Result<(), WalkError> {
            let Self(probe, tree) = self;
            let mut stack = vec![tree.root()];
            let mut children = Vec::new();
            while let Some(node) = stack.pop() {
                let facts = tree.node(node);
                let start = u32::from(facts.span.start);
                let end = u32::from(facts.span.end);
                if start == probe.target_start && end == probe.target_end {
                    let value = tree.fact(node, probe.property)?;
                    if value != SyntaxValue::Absent {
                        probe.value = value;
                        return Ok(());
                    }
                }
                if start <= probe.target_start && probe.target_end <= end {
                    children.clear();
                    tree.children(node, &mut children);
                    for child in children.iter().rev().copied() {
                        stack.push(child);
                    }
                }
            }
            Ok(())
        }
    }

    let worker = contracts::walk();
    let prefix = "fn _e() { let _ = ";
    let suffix = "; }";
    let wrapped = format!("{prefix}{text}{suffix}");
    let trimmed = text.trim();
    let trim_offset = text.find(trimmed).unwrap_or(0);
    let target_start = u32::try_from(prefix.len() + trim_offset).unwrap_or(0);
    let target_end = u32::try_from(prefix.len() + trim_offset + trimmed.len()).unwrap_or(0);
    let mut probe = ExprProbe {
        property,
        target_start,
        target_end,
        value: SyntaxValue::Absent,
    };
    let mut storage = worker.storage();
    let _status = open_tree_session(&worker, &mut probe, &mut storage).open_tree(
        "case.rs".into(),
        wrapped.as_bytes().into(),
        TokenDemand::NodesOnly,
        ryo_language::walk::concepts::syntax_tree::schema::FlowDemand::Dormant,
    );
    probe.value
}

fn open_tree_session<'a, P, C>(
    provider: &'a P,
    consumer: &'a mut C,
    storage: &'a mut P::Storage,
) -> P::Session<'a, C>
where
    P: ryo_language::walk::concepts::syntax_tree_provider::interface::SyntaxTreeProviderServicePort,
    C: TreeConsumerServicePort + 'a,
{
    P::Session::from((provider, consumer, storage))
}

/// Compare typed operands on both sides of a structural guard.
fn expression_compatibility_respects_cast_and_macro_boundaries() {
    let key = |text: &str| probe_rust_expr_fact(text, SyntaxProperty::ExpressionKey);
    let same = |lhs: &str, rhs: &str| {
        let (SyntaxValue::Expression(left), SyntaxValue::Expression(right)) = (key(lhs), key(rhs))
        else {
            panic!("missing expression")
        };
        Compatibility::from((&left, &right)) == Compatibility::Compatible
            && Compatibility::from((&right, &left)) == Compatibility::Compatible
    };
    for (left, right, expected) in [
        ("1", "1_u32", true),
        ("0x1", "1", true),
        ("1u8", "1u16", false),
        ("stringify!(1u8)", "stringify!(1u16)", false),
        ("stringify!(1)", "stringify!(0x1)", false),
        ("{ 0.1f32 }", "{ 0.1 }", true),
        ("0.1f32 as f64", "0.1 as f64", false),
        ("(0.1f32) as f64", "(0.1) as f64", false),
        ("f64::from(0.1f32)", "f64::from(0.1)", false),
        ("f64::from(0.1f64)", "f64::from(0.1)", true),
        ("f64::from(-(0.1f32))", "f64::from(-0.1)", false),
        ("(0.1f32).to_bits()", "(0.1).to_bits()", false),
        ("x.method(0.1f32)", "x.method(0.1)", false),
        ("(0.1f32 + 0.2) as f64", "(0.1 + 0.2) as f64", false),
        ("(0.1f32 + 0.2) as f64", "(0.1 + 0.2f32) as f64", true),
        ("i64::from(!0u8)", "i64::from(!0)", false),
        ("i64::from(!0i32)", "i64::from(!0)", true),
        ("(!0u8) as u32", "(!0) as u32", false),
        ("(!0u32) as u32", "(!0) as u32", true),
        ("(!0u32) as u64", "(!0) as u64", false),
        ("(!0i32) as u32", "(!0) as u32", true),
        ("(x + 0.1f32) as f64", "(x + 0.1) as f64", true),
        ("f(x + 0.1f32)", "f(x + 0.1)", true),
        ("(x + 0.1f32).to_bits()", "(x + 0.1).to_bits()", true),
        ("(1 as f64, 0.1f32)", "(1 as f64, 0.1)", true),
        ("m!((1)) + 0.1f32", "m!((1)) + 0.1", true),
        ("obj\x0B.field", "obj.field", true),
        ("x + 0.1f32", "x + 0.1", true),
        ("0.1f32", "0.1f64", false),
    ] {
        assert_eq!(same(left, right), expected, "{left} versus {right}");
    }
}

/// Check expression structure and effects.
fn expression_structure_and_effects() -> Value {
    expression_compatibility_respects_cast_and_macro_boundaries();
    let key = |text: &str| probe_rust_expr_fact(text, SyntaxProperty::ExpressionKey);
    let order = |text: &str| {
        let SyntaxValue::FloatOrder { key: value, .. } =
            probe_rust_expr_fact(text, SyntaxProperty::NumericOrder)
        else {
            panic!("missing numeric order for {text}");
        };
        value
    };
    // x < 2.0 && x > 1f64 is satisfiable.
    assert!(order("1f64") < order("2.0"));
    assert_eq!(order("1f32"), order("1.0"));
    assert_eq!(order("16777217f32"), order("16777216.0f32"));
    assert_eq!(order("1.00000001f32"), order("1.0f32"));
    assert_ne!(order("1.00000001f64"), order("1.0f64"));
    assert_ne!(key("(a + b) * c"), key("a + (b * c)"));
    assert_ne!(key("1"), SyntaxValue::Absent);
    assert_eq!(key("1unknown"), SyntaxValue::Absent);
    assert_eq!(
        probe_rust_expr_fact("0.1bad", SyntaxProperty::NumericOrder),
        SyntaxValue::Absent
    );
    assert_ne!(key("1.5"), SyntaxValue::Absent);
    assert_eq!(key("1.5"), key("1.50"));
    assert_eq!(key("{ /* note */ a }"), key("{ a }"));
    for text in [
        "x = 5", "x += 1", "return 2", "break", "continue", "loop {}",
    ] {
        assert_eq!(
            probe_rust_expr_fact(text, SyntaxProperty::ExpressionPure),
            SyntaxValue::Number(0_i64.into()),
            "{text}"
        );
    }
    "verified"
}

/// Check warnings only controls warning levels.
fn warnings_only_controls_warning_levels() -> Value {
    let worker = contracts::walk();
    for (level, expected) in [
        ("warn", Disposition::Suppress),
        ("deny", Disposition::Publish),
        ("forbid", Disposition::Publish),
    ] {
        let source = format!("#![allow(warnings)]\n#[{level}(clippy::x)] fn f() {{}}");
        let mut facts = Default::default();
        let end = u32::try_from(source.len()).expect("small file");
        let inner = u32::try_from(source.find('\n').expect("two levels")).expect("small file");
        let outer = u32::try_from(source.find(" fn").expect("owner")).expect("small file");
        let annotation = |start: u32, stop: u32| ScopedAnnotation {
            span: ByteSpan {
                start: start.into(),
                end: stop.into(),
            },
            owner: ByteSpan {
                start: start.into(),
                end: end.into(),
            },
        };
        worker.prepare(
            source.as_bytes().into(),
            &[annotation(0, inner), annotation(inner + 1, outer)],
            &mut facts,
        );
        assert_eq!(
            worker.decide(
                &facts,
                SuppressionRequest {
                    kind: SuppressionKind::Attributes,
                    argument: "clippy::x".into(),
                    span: ByteSpan {
                        start: (end - 2).into(),
                        end: end.into()
                    },
                }
            ),
            expected,
            "{level}"
        );
    }
    "verified"
}
