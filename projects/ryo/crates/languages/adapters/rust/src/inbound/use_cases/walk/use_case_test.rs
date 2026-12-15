//! Behavioral tests for the `walk` use case: recognition, coverage, vocabulary, error propagation,
//! demand handling (`Columns` and `Exists`), and unsupported named relations.

use super::fixtures::{
    CountingKit, FillProbe, FillSummary, UnsupportedNamedVisitor, all_columns, declining_walk,
    failing_walk, failing_walk_with,
};
use crate::cases::{Case, CaseName, Expect, Matched, Word, run, selects};
use crate::domain::file_view::interface::{FileViewServicePort, RelationScopeServicePort};
use crate::domain::file_view::types::{FileParts, RustFile, VisitScope};
use crate::domain::mention::constants::MENTION;
use crate::domain::syntax::types::{Kind, kind_bits, kinds};
use crate::domain::tokens::types::Token;
use crate::fixtures::contracts::{walk, walk_with};
use ryo_language::walk::interface::{WalkProviderServicePort, WalkUseCase as _};
use ryo_language::{
    AbsenceCause, ByteSlice, Count, Coverage, Demand, FactAnswer, FieldRequest, FileId,
    FileRelation, FillExtent, Fillers, Flag, LanguageNaming, NoteRequest, Recognition, Relation,
    SourcePath, TextCarriage, WalkError, WalkRequest,
};
use ryo_language::{Dictionary, Elements, Position, Symbol, Symbols};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

/// Scenarios exercised against `WalkUseCase` and `Fillers`.
#[derive(Clone, Copy)]
enum Given {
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
        expect: Expect::Refusal(|err| selects(Matched(matches!(err, WalkError::Library)))),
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
fn spells_for<W>(walk: &W, kind: ryo_language::KindBits) -> TextCarriage
where
    W: WalkProviderServicePort<Instruments = crate::fixtures::contract::QuietKit> + Fillers,
{
    walk.spells(kind)
}

/// Runs `coverage` for a concrete `Fillers` implementation.
fn coverage_for<W>(walk: &W, relation: Relation) -> Coverage
where
    W: WalkProviderServicePort<Instruments = crate::fixtures::contract::QuietKit> + Fillers,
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
    W: WalkProviderServicePort<
            Instruments = crate::fixtures::contract::QuietKit,
            Scratch = crate::inbound::use_cases::walk::use_case::RustScratch,
        >,
{
    let request = WalkRequest {
        path: SourcePath::from("sample.rs"),
        file: FileId::from(0_u32),
        source: ByteSlice::from(b"fn f() {}".as_slice()),
        fields: FieldRequest::Wanted,
    };
    let mut scratch = crate::inbound::use_cases::walk::use_case::RustScratch::default();
    let mut file_tree = ryo_language::FileTrees::empty(
        &ryo_language::testing::trees::factory::new(crate::fixtures::contract::QuietKit),
    );
    let tree = ryo_language::TreeRead::writer(&mut file_tree, Count(kinds().count()));
    let mut visitor = UnsupportedNamedVisitor {
        worker: instance,
        unknown,
        unsupported: Flag::Lowered,
    };
    ryo_language::walk::factory::new(instance, tree, &mut scratch, &mut visitor).walk(request)?;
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
        (FactAnswer::Answered(FillExtent::Asked), 4, 1) => "asked,4,1",
        _ => "unexpected",
    }
}

/// Verifies that the linked walk wrapper accepts `LanguageNaming::Named` on Rust files.
fn probe_accepts_named() -> Result<&'static str, WalkError> {
    let linked = crate::fixtures::contracts::linked().map_err(|_err| WalkError::Library)?;
    let mut reader = linked.walk().open();
    let (_file_tree, mut symbols) = (
        ryo_language::FileTrees::empty(&ryo_language::testing::trees::factory::new(
            crate::fixtures::contract::QuietKit,
        )),
        Symbols::default(),
    );
    let mut visited = false;
    reader.visit(
        ryo_language::VisitRequest {
            request: WalkRequest {
                path: SourcePath::from("sample.rs"),
                file: FileId::from(0_u32),
                source: ByteSlice::from(b"fn f() {}".as_slice()),
                fields: FieldRequest::Wanted,
            },
            naming: LanguageNaming::Named,
            notes: NoteRequest::Unwanted,
            words: ryo_language::WordRequest::Unwanted,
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
    let kit = CountingKit::default();
    let bad = failing_walk_with(kit.clone());
    let storage = CountingKit::default();
    let result = FillProbe::new(
        &bad,
        storage.clone(),
        ryo_language::FileTrees::empty(&ryo_language::testing::trees::factory::new(
            storage.clone(),
        )),
    )
    .fill(
        SourcePath::from("sample.rs"),
        ByteSlice::from(b"fn f() {}".as_slice()),
        Relation::Function,
        all_columns(Count::from(4_usize)),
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
            &walk_with(kit.clone()),
            kit.clone(),
            ryo_language::FileTrees::empty(&ryo_language::testing::trees::factory::new(
                kit.clone(),
            )),
        )
        .fill(
            SourcePath::from("sample.rs"),
            ByteSlice::from(b"fn alpha() {}".as_slice()),
            Relation::Function,
            all_columns(Count::from(4_usize)),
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
            &walk_with(kit.clone()),
            kit.clone(),
            ryo_language::FileTrees::empty(&ryo_language::testing::trees::factory::new(
                kit.clone(),
            )),
        )
        .fill(
            SourcePath::from("sample.rs"),
            ByteSlice::from(
                include_bytes!("../../../../tests/fixtures/relations/syntax_error/input.rs")
                    .as_slice(),
            ),
            Relation::ExpressionShape,
            all_columns(Count::from(4_usize)),
        )?;
        assert!(
            matches!(summary.answer, FactAnswer::Partial(_)),
            "{:?}",
            summary.answer
        );
        assert_eq!(kit.enters.load(Ordering::Relaxed), 1, "enter {point}");
        assert_eq!(kit.leaves.load(Ordering::Relaxed), 1, "leave {point}");
    }
    let kit = CountingKit {
        point: Some("ryo_rust::domain::rust_shapes::service::RustShapesService.prepare".into()),
        ..CountingKit::default()
    };
    let instance_with_probe = walk_with(kit.clone());
    for (relation, calls, rows) in [
        (Relation::Function, 0_usize, 1_usize),
        (Relation::ExpressionShape, 1, 34),
    ] {
        let answer = FillProbe::new(
            &instance_with_probe,
            kit.clone(),
            ryo_language::FileTrees::empty(&ryo_language::testing::trees::factory::new(
                kit.clone(),
            )),
        )
        .fill(
            SourcePath::from("sample.rs"),
            ByteSlice::from(
                include_bytes!("../../../../tests/fixtures/relations/expression_shape/input.rs")
                    .as_slice(),
            ),
            relation,
            all_columns(Count::from(4_usize)),
        )?;
        assert_eq!(answer.answer, FactAnswer::Answered(FillExtent::Asked));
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
    fn clear_symbols(&self, symbols: &mut Symbols) {
        let _previous = self.resets.fetch_add(1, Ordering::Relaxed);
        self.view.clear_symbols(symbols);
    }

    fn split<'a>(&self, file: &'a mut RustFile<'_>) -> FileParts<'a> {
        self.view.split(file)
    }

    fn visited(&self, elements: &Elements, scope: VisitScope) -> impl Iterator<Item = Position> {
        let seen = match scope {
            VisitScope::OwnOnly => &self.own,
            VisitScope::WithExpansions => &self.expanded,
        };
        let _previous = seen.fetch_add(1, Ordering::Relaxed);
        self.view.visited(elements, scope)
    }

    fn intern_derived(
        &self,
        symbols: &mut Symbols,
        source: ByteSlice<'_>,
        text: ryo_language::NameText<'_>,
    ) -> Symbol {
        let _previous = self.derived.fetch_add(1, Ordering::Relaxed);
        self.view.intern_derived(symbols, source, text)
    }

    /// Read source or derived spelling from this worker's symbol table.
    fn text_of<'a>(
        &self,
        symbols: &'a Symbols,
        source: ByteSlice<'a>,
        value: Symbol,
    ) -> ryo_language::SymbolText<'a> {
        let spelling = self.view.text_of(symbols, source, value);
        if matches!(spelling,ryo_language::SymbolText::Text(name) if <&str>::from(name) == "self") {
            let _previous = self.self_reads.fetch_add(1, Ordering::Relaxed);
        }
        spelling
    }

    fn cell(
        &self,
        value: Symbol,
        symbols: &Symbols,
        source: ByteSlice<'_>,
        words: &mut Dictionary,
    ) -> Symbol {
        let _previous = self.cells.fetch_add(1, Ordering::Relaxed);
        self.view.cell(value, symbols, source, words)
    }

    fn fill_relation<'a>(
        &'a self,
        file: &'a mut RustFile<'_>,
    ) -> impl RelationScopeServicePort + 'a {
        self.view.fill_relation(file)
    }
}

/// Simulate a parser that could not recover function names.
#[derive(Clone, Copy)]
struct WithoutFunctionNames;

impl crate::domain::scopes::interface::ScopesServicePort for WithoutFunctionNames {
    fn enclosing_function(&self, tree: &ryo_language::Tree<'_>, at: Position) -> Option<Position> {
        crate::domain::scopes::factory::new(
            crate::fixtures::contract::QuietKit,
            ryo_language::CellsService,
        )
        .enclosing_function(tree, at)
    }

    fn enclosing_scope(&self, tree: &ryo_language::Tree<'_>, at: Position) -> Position {
        crate::domain::scopes::factory::new(
            crate::fixtures::contract::QuietKit,
            ryo_language::CellsService,
        )
        .enclosing_scope(tree, at)
    }

    fn owner(&self, tree: &ryo_language::Tree<'_>, at: Position) -> ryo_language::NodeId {
        crate::domain::scopes::factory::new(
            crate::fixtures::contract::QuietKit,
            ryo_language::CellsService,
        )
        .owner(tree, at)
    }

    fn is_nameless_function(
        &self,
        tree: &ryo_language::Tree<'_>,
        at: Position,
    ) -> crate::domain::scopes::types::Namelessness {
        use crate::domain::scopes::types::Namelessness;
        if crate::domain::syntax::service::kind(tree, at)
            == Kind::Node(crate::domain::nodes::types::Node::Fn)
        {
            Namelessness::Nameless
        } else {
            Namelessness::Named
        }
    }
}

/// Exercise nested writers through the same worker.
fn probe_selected_view() -> Result<&'static str, WalkError> {
    use crate::fixtures::contract::QuietKit;
    use ryo_language::{FileTrees as _, RelationsItem as _};
    let trees = ryo_language::testing::trees::factory::new(QuietKit);

    let dictionaries = ryo_language::testing::dictionaries::factory::new(QuietKit);
    let selected = ObservedView::from(crate::fixtures::contracts::file_view(
        QuietKit,
        dictionaries,
        ryo_language::ElementReadsService,
    ));
    let worker = crate::fixtures::contracts::build_worker(
        QuietKit,
        crate::fixtures::contracts::RustLanguageInputs {
            lookup: trees.lookup().clone(),
            language: crate::domain::language::factory::new(QuietKit),
        },
        selected.clone(),
        ryo_language::ElementReadsService,
        ryo_language::CellsService,
        WithoutFunctionNames,
        ryo_language::DecodedService,
    );
    let ordinary = walk();
    for (relation, columns, [own, expanded, cells, derived]) in [
        (
            Relation::Comment,
            ryo_language::Comment::TYPED_COLUMNS.len(),
            [1, 0, 1, 1],
        ),
        (
            Relation::Function,
            ryo_language::Function::TYPED_COLUMNS.len(),
            [1, 0, 1, 0],
        ),
        (
            Relation::NumericLiteral,
            ryo_language::NumericLiteral::TYPED_COLUMNS.len(),
            [0, 1, 2, 2],
        ),
    ] {
        let path = SourcePath::from("sample.rs");
        let source = ByteSlice::from(b"// heading\nfn sample() { let n = 123; }".as_slice());
        let expected = FillProbe::new(&ordinary, QuietKit, trees.empty()).fill(
            path,
            source,
            relation,
            all_columns(Count::from(columns)),
        )?;
        let actual = FillProbe::new(&worker, QuietKit, trees.empty()).fill(
            path,
            source,
            relation,
            all_columns(Count::from(columns)),
        )?;
        for answer in [expected, actual] {
            assert_eq!(answer.answer, FactAnswer::Answered(FillExtent::Asked));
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
    assert_eq!(selected.derived.load(Ordering::Relaxed), 12);
    let source = ByteSlice::from(b"fn sample() {}".as_slice());
    let columns = Count::from(ryo_language::Scope::TYPED_COLUMNS.len());
    let expected = FillProbe::new(&ordinary, QuietKit, trees.empty()).fill(
        path,
        source,
        Relation::Scope,
        all_columns(columns),
    )?;
    let actual = FillProbe::new(&worker, QuietKit, trees.empty()).fill(
        path,
        source,
        Relation::Scope,
        all_columns(columns),
    )?;
    assert_eq!(actual.answer, FactAnswer::Answered(FillExtent::Asked));
    assert_eq!(usize::from(expected.rows), 2);
    assert_eq!(usize::from(actual.rows), 1);
    Ok("observed")
}

fn probe_library_error() -> Result<&'static str, WalkError> {
    let bad = failing_walk();
    drop(
        FillProbe::new(
            &bad,
            crate::fixtures::contract::QuietKit,
            ryo_language::FileTrees::empty(&ryo_language::testing::trees::factory::new(
                crate::fixtures::contract::QuietKit,
            )),
        )
        .fill(
            SourcePath::from("sample.rs"),
            ByteSlice::from(b"fn f() {}".as_slice()),
            Relation::Function,
            all_columns(Count::from(4_usize)),
        )?,
    );
    Ok("unexpected")
}

/// Executes one `walk` behavioral scenario.
fn subject(given: Given) -> Result<&'static str, WalkError> {
    let instance = walk();
    match given {
        Given::KindCount => {
            if kind_count_of(&instance) == 326 && kinds().count() == 326 {
                Ok("326")
            } else {
                Ok("mismatch")
            }
        }
        Given::Spells => {
            let ident = spells_for(&instance, kind_bits(Kind::Token(Token::Ident)));
            let err = spells_for(&instance, kind_bits(Kind::Token(Token::Error)));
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
            match declining_walk().recognizes(SourcePath::from("src/lib.rs")) {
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
                crate::fixtures::contract::QuietKit,
                ryo_language::FileTrees::empty(&ryo_language::testing::trees::factory::new(
                    crate::fixtures::contract::QuietKit,
                )),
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
                name: ryo_language::NameRef::literal("not-a-rust-relation"),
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
    check_path_readers();
    check_numeric_decoder();
    run(CASES, Word::Succeeds, subject);
}

#[test]
fn refuses() {
    run(CASES, Word::Refuses, subject);
}

fn verify_rust_declared_columns(
    file: &mut ryo_language::NumberedFile<'_>,
    syms: &Symbols,
    src_bytes: ByteSlice<'_>,
    identifier: ryo_language::IdentifierClassifier,
    columns: &[ryo_language::DeclaredColumn],
) -> usize {
    use crate::fixtures::contract::ColumnSink;
    use ryo_language::{
        Catalog as _, CatalogService, ColumnNumber, ColumnSet, NameText, Spelling,
        SymbolTable as _, SymbolTableService, SymbolText, TextId, TextLookup, WordForm,
    };
    use std::collections::HashSet;

    let mut token_words: HashSet<String> = HashSet::new();
    for &sym in file.words {
        if sym != Symbol::NO_SYMBOL
            && let SymbolText::Text(name) = SymbolTableService.text_of(syms, src_bytes, sym)
        {
            let _inserted = token_words.insert(<&str>::from(name).to_owned());
        }
    }
    let mut checked_rows = 0_usize;
    for decl in columns {
        let rel = CatalogService
            .all()
            .iter()
            .copied()
            .find(|&candidate| CatalogService.name(candidate) == decl.relation)
            .expect("unknown declared relation");
        let col_idx = CatalogService
            .columns(rel)
            .iter()
            .position(|&col| CatalogService.column_name(col) == decl.column)
            .expect("declared column must exist in relation");
        let width = CatalogService.kinds(rel).len();
        let cols: Box<[ColumnNumber]> = (0..width)
            .map(|idx| ColumnNumber::from(u32::try_from(idx).unwrap_or(u32::MAX)))
            .collect();
        let demand = Demand::Columns(ColumnSet(cols));
        let mut sink = ColumnSink::default();
        let answer = file.facts.fill(rel, &demand, file.fact_words, &mut sink);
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
            let bytes: &[u8] = ryo_language::TextBytes::from(&file.fact_words[id]).into();
            if ryo_language::Lookup::find(
                &ryo_language::testing::dictionaries::factory::new(
                    crate::fixtures::contract::QuietKit,
                ),
                &*file.fact_words,
                ryo_language::TextBytes::from(&file.fact_words[id]),
            ) != TextLookup::Found(id)
            {
                continue;
            }
            let Ok(raw) = core::str::from_utf8(bytes) else {
                continue;
            };
            let spelling = match decl.spelling {
                Spelling::Whole => raw,
                Spelling::LastSegment(sep) => raw.rsplit(char::from(sep)).next().unwrap_or(raw),
            };
            let mut form = [WordForm::NotIdentifier];
            identifier(&[NameText::from(spelling)], &mut form);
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
    use ryo_language::{NameText, SourceWords, WordForm, WordRequest};

    let linked = crate::fixtures::contracts::linked().expect("link rust");
    let SourceWords::Declared {
        identifier,
        columns,
    } = linked.walk().source_words()
    else {
        panic!("Rust must declare SourceWords::Declared");
    };
    assert!(!columns.is_empty(), "Rust must declare source-word columns");
    let mut forms = [WordForm::NotIdentifier, WordForm::Identifier];
    identifier(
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
    let mut reader = linked.walk().open();
    let mut symbols = Symbols::default();
    let mut checked_rows = 0_usize;
    let src_bytes = ByteSlice::from(source.as_bytes());
    reader
        .visit(
            ryo_language::VisitRequest {
                request: WalkRequest {
                    path: SourcePath::from("contract.rs"),
                    file: FileId::from(0_u32),
                    source: src_bytes,
                    fields: FieldRequest::Wanted,
                },
                naming: LanguageNaming::Detected,
                notes: NoteRequest::Unwanted,
                words: WordRequest::Wanted,
            },
            &mut symbols,
            &mut |mut file, syms| {
                checked_rows +=
                    verify_rust_declared_columns(&mut file, syms, src_bytes, identifier, columns);
            },
        )
        .expect("visit contract.rs");
    assert!(
        checked_rows > 0_usize,
        "contract test must verify emitted identifier rows"
    );
}

/// An alternate view sees the same decoded paths and the root kit records the stream.
fn check_path_readers() {
    let kit = CountingKit {
        point: Some("ryo_rust::domain::references::service::ReferenceWriter.reference_rows".into()),
        ..CountingKit::default()
    };
    let selected = ObservedView::from(crate::fixtures::contracts::file_view(
        kit.clone(),
        ryo_language::testing::dictionaries::factory::new(kit.clone()),
        ryo_language::ElementReadsService,
    ));
    let worker = crate::fixtures::contracts::build_worker(
        kit.clone(),
        crate::fixtures::contracts::RustLanguageInputs {
            lookup: ryo_language::FileTrees::lookup(&ryo_language::testing::trees::factory::new(
                kit.clone(),
            ))
            .clone(),
            language: crate::domain::language::factory::new(kit.clone()),
        },
        selected.clone(),
        ryo_language::ElementReadsService,
        ryo_language::CellsService,
        crate::domain::scopes::factory::new(kit.clone(), ryo_language::CellsService),
        ryo_language::DecodedService,
    );
    let source = include_str!("../../../../tests/fixtures/relations/reference/input.rs");
    let expected = crate::fixtures::relation_fixture("reference").rows;
    assert_eq!(
        FillProbe::new(
            &worker,
            kit.clone().clone(),
            ryo_language::FileTrees::empty(&ryo_language::testing::trees::factory::new(
                kit.clone()
            ))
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
            kit.clone().clone(),
            ryo_language::FileTrees::empty(&ryo_language::testing::trees::factory::new(
                kit.clone()
            ))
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
            ryo_language::FileTrees::empty(&ryo_language::testing::trees::factory::new(kit))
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
    use crate::fixtures::contract::QuietKit;
    use crate::fixtures::decode::{Cell, RewrittenNumber};
    use ryo_language::NumericLiteral;

    let decoder = RewrittenNumber::default();
    let worker = crate::fixtures::contracts::build_worker(
        QuietKit,
        crate::fixtures::contracts::RustLanguageInputs {
            lookup: ryo_language::FileTrees::lookup(&ryo_language::testing::trees::factory::new(
                QuietKit,
            ))
            .clone(),
            language: crate::domain::language::factory::new(QuietKit),
        },
        crate::fixtures::contracts::file_view(
            QuietKit,
            ryo_language::testing::dictionaries::factory::new(QuietKit),
            ryo_language::ElementReadsService,
        ),
        ryo_language::ElementReadsService,
        ryo_language::CellsService,
        crate::domain::scopes::factory::new(QuietKit, ryo_language::CellsService),
        decoder.clone(),
    );
    let source = "fn f(){let n=(0xff_u16,1_0.5f64);}";
    let ordinary = FillProbe::new(
        &walk(),
        QuietKit,
        ryo_language::FileTrees::empty(&ryo_language::testing::trees::factory::new(QuietKit)),
    )
    .read::<NumericLiteral>("n.rs", source);
    let selected = FillProbe::new(
        &worker,
        QuietKit,
        ryo_language::FileTrees::empty(&ryo_language::testing::trees::factory::new(QuietKit)),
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
        ryo_language::FileTrees::empty(&ryo_language::testing::trees::factory::new(QuietKit)),
    )
    .read::<ryo_language::StringLiteral>("s.rs", text);
    assert_eq!(strings.len(), 1);
    assert_eq!(strings[0][2], Cell::Name("selected.rs".into()));
}
