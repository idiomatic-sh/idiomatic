//! Tests for `ClausesService`, clause interning, B1 gate narrowing, B2 plain-glob provenance, and early skip.

use super::interface::Clauses as _;
use super::service::{ClausesService, intern_shape_clause, intern_word_clause};
use super::types::{
    BindingClausePlan, ClauseSpelling, ClauseTable, CutStatus, EarlyRetireEligibility, RawClause,
    UnsatisfiableFlag,
};
use crate::screen::concepts::compile::types::WitnessProgram;
use crate::screen::concepts::exact::service::ExactAnalyzer;
use crate::screen::interface::ScreenFile;
use crate::screen::types::{
    Completeness, DomainDemand, Facts, ParseRecovery, PositionWords, ProjectionCoverage, RowsKnown,
    ScreenScratch, ScreenWord, Screens, Verdict, WordMatch, WordScan,
};
use bumpalo::Bump;
use instrumentation::Off;
use rustc_hash::{FxHashMap, FxHashSet};
use ryo_language::{ByteSlice, SourcePath};
use ryo_operators::{
    AntijoinArguments, CompareService, CountMark, ExpressionColumn, FrontierPlace, Function,
    FunctionCall, KernelsService, LiteralText, LogicalNode, OperatorCall, PlanConstant,
    PlanExpression, PlanInput, PlanInputList, PlanNodeId, PlanNumber, Prepare as _, PrepareService,
    PreparedProgram, ProbeMark, RelationInput, RowCondition, SelectArguments, SelectItem,
    SelectSource, SelectedColumns, SetArguments, SourceAlias, StepInputs, StepNumber, StepScope,
    TreeForm, TreeInput, WholeNumber, WorklistArguments,
};
use ryo_plan::BindingNumber;
use ryo_relations::{Catalog as _, CatalogService, Relation};
use ryo_symbols::{FrozenDictionary, TextBytes, TextId, TextLookup};
use ryo_table::{
    CellKind, CellWord, ColumnName, ColumnNumber, ColumnRead, Count, NameText, Offset, RowCount,
    RowNumber, Shape, ShapeColumn, StoredRead, TableColumns,
};
use ryo_tree::{FieldCode, FileTree, KindBits, Presence, TreeWrite as _};
use std::collections::BTreeSet;
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

#[derive(Clone, Copy)]
struct DummyReader;
#[derive(Clone, Copy)]
struct DummyCursor;
impl ColumnRead for DummyCursor {
    fn at(&self, _row: RowNumber) -> CellWord {
        CellWord::from(0_u64)
    }
    fn direct_slice(&self) -> ryo_table::DirectSlice<'_> {
        ryo_table::DirectSlice::Translated
    }
}
impl StoredRead for DummyReader {
    fn width(&self) -> Count {
        Count::from(0_usize)
    }
    fn kind(&self, _column: ColumnNumber) -> CellKind {
        CellKind::Number
    }
    fn rows(&self) -> RowCount {
        RowCount::from(0_usize)
    }
    fn cell(&self, _row: RowNumber, _column: ColumnNumber) -> CellWord {
        CellWord::from(0_u64)
    }
}
impl TableColumns for DummyReader {
    type Cursor<'c> = DummyCursor;
    fn column(&self, _column: ColumnNumber) -> Self::Cursor<'_> {
        DummyCursor
    }
}

struct CountingFile<'a> {
    tree: FileTree,
    words: Vec<TextId>,
    words_asked: AtomicUsize,
    facts_asked: AtomicUsize,
    rows_known_asked: AtomicUsize,
    any_word_asked: AtomicUsize,
    complete: Completeness,
    partials: Vec<Relation>,
    field_words: &'a [CellWord],
}

impl ScreenFile for CountingFile<'_> {
    type Tree = FileTree;
    type Reader<'r>
        = DummyReader
    where
        Self: 'r;

    fn tree(&self) -> &Self::Tree {
        &self.tree
    }
    fn source(&self) -> ByteSlice<'_> {
        ByteSlice::from(b"".as_slice())
    }
    fn path(&self) -> SourcePath<'_> {
        SourcePath::from("src/demo.ext")
    }
    fn parse(&self) -> ParseRecovery {
        ParseRecovery::Whole
    }
    fn words(&self) -> PositionWords<'_> {
        let _prev = self.words_asked.fetch_add(1_usize, Ordering::SeqCst);
        PositionWords::Projected(&self.words)
    }
    fn complete(&self) -> Completeness {
        self.complete
    }
    fn read_in_part(&self) -> std::borrow::Cow<'_, [Relation]> {
        std::borrow::Cow::Borrowed(&self.partials)
    }
    fn rows_known(&self, _relation: Relation) -> RowsKnown {
        let _prev = self.rows_known_asked.fetch_add(1_usize, Ordering::SeqCst);
        RowsKnown::Unknown
    }
    fn facts(&self, _relation: Relation) -> Facts<Self::Reader<'_>> {
        let _prev = self.facts_asked.fetch_add(1_usize, Ordering::SeqCst);
        Facts::Unknown
    }
    fn any_word(
        &self,
        _relation: Relation,
        _column: ColumnNumber,
        _test: impl FnMut(ScreenWord<'_>) -> WordMatch,
    ) -> WordScan {
        let _prev = self.any_word_asked.fetch_add(1_usize, Ordering::SeqCst);
        WordScan::Unknown
    }
    fn test_text(
        &self,
        _word: TextId,
        test: impl for<'w> FnOnce(TextBytes<'w>) -> WordMatch,
    ) -> WordMatch {
        test(TextBytes::from(b"".as_slice()))
    }
    fn field_words(&self) -> &[CellWord] {
        self.field_words
    }
    fn find(&self, _spelling: TextBytes<'_>) -> TextLookup {
        TextLookup::Missing
    }
    fn projection_domain(&self, _binding: BindingNumber, _place: FrontierPlace) -> DomainDemand {
        DomainDemand::Unneeded
    }
}

fn build_tree(kinds: &[u16], fields: &[u16]) -> FileTree {
    let mut tree = FileTree::default();
    let mut writer = ryo_tree::tree_write::service::writer(&mut tree, Count::from(16_usize));
    for (&kind, &field) in kinds.iter().zip(fields.iter()) {
        writer.enter_node(
            KindBits::from(kind),
            FieldCode::from(field),
            Offset::from(0_u32),
        );
    }
    for _ in kinds {
        writer.leave_node(Offset::from(1_u32));
    }
    let _done = ryo_tree::tree_write::service::finished(&mut writer);
    tree
}

fn counting_file(
    tree: FileTree,
    complete: Completeness,
    field_words: &[CellWord],
) -> CountingFile<'_> {
    CountingFile {
        tree,
        words: Vec::new(),
        words_asked: AtomicUsize::new(0_usize),
        facts_asked: AtomicUsize::new(0_usize),
        rows_known_asked: AtomicUsize::new(0_usize),
        any_word_asked: AtomicUsize::new(0_usize),
        complete,
        partials: Vec::new(),
        field_words,
    }
}

fn col(name: &str) -> ColumnName {
    ColumnName::from(name.to_owned())
}

fn syntax_tree_shape() -> Shape {
    Shape::from(vec![
        ShapeColumn {
            name: col("id"),
            kind: CellKind::Node,
        },
        ShapeColumn {
            name: col("kind"),
            kind: CellKind::Symbol,
        },
        ShapeColumn {
            name: col("text"),
            kind: CellKind::Symbol,
        },
        ShapeColumn {
            name: col("file"),
            kind: CellKind::File,
        },
        ShapeColumn {
            name: col("span"),
            kind: CellKind::Span,
        },
    ])
}

fn call_expr(func: Function, name: &str, lit: &str) -> PlanExpression {
    PlanExpression::Call(FunctionCall {
        function: func,
        arguments: vec![
            PlanExpression::Column(ExpressionColumn {
                column: col(name),
                alias: SourceAlias::Unwritten,
            }),
            PlanExpression::Literal(PlanConstant::Text(LiteralText::from(lit.to_owned()))),
        ],
    })
}

fn select_call(from: usize, columns: SelectedColumns, cond: RowCondition) -> OperatorCall {
    OperatorCall::Select(SelectArguments {
        sources: vec![SelectSource {
            step: StepNumber::from(from),
            alias: SourceAlias::Unwritten,
        }],
        columns,
        condition: cond,
        probe: ProbeMark::Unmarked,
        count: CountMark::Unmarked,
    })
}

fn prepare_chain(
    calls: &[(&OperatorCall, &[usize])],
) -> (PreparedProgram, PlanNodeId, FrozenDictionary) {
    let shape = syntax_tree_shape();
    let cols: Vec<ColumnNumber> = (0_u32..5_u32).map(ColumnNumber::from).collect();
    let tree_in = PlanInput::Tree(TreeInput {
        relation: RelationInput::from(0_u32),
        catalog: Relation::SyntaxTree,
        slot: Count::from(0_usize),
        form: TreeForm::Elements,
        columns: &cols,
    });
    let input_vecs: Vec<Vec<PlanInput<'_>>> = calls
        .iter()
        .map(|&(_, deps)| {
            if deps.is_empty() {
                vec![tree_in]
            } else {
                deps.iter()
                    .map(|&dep| PlanInput::Node(PlanNodeId::from(u32::try_from(dep).unwrap_or(0))))
                    .collect()
            }
        })
        .collect();
    let mut logical = ryo_operators::prepare::service::logical_program();
    ryo_operators::prepare::service::input(&mut logical, tree_in, shape);
    let mut last = PlanNodeId::from(0_u32);
    for (&(call, _), ins) in calls.iter().zip(input_vecs.iter()) {
        last = ryo_operators::prepare::service::node(
            &mut logical,
            LogicalNode {
                call,
                inputs: PlanInputList(ins),
                scope: StepScope::PerFile,
            },
        );
    }
    let prepare = PrepareService::new(KernelsService::new(CompareService::new(Off), Off), Off);
    let mut dict = ryo_symbols::intern::service::layer(&FrozenDictionary::default());
    let prepared = prepare
        .prepare(&logical, &[], &mut dict)
        .expect("prepare graph");
    (prepared, last, ryo_symbols::intern::service::freeze(dict))
}

fn clause_count(calls: &[(&OperatorCall, &[usize])]) -> usize {
    let (plan, root, dict) = prepare_chain(calls);
    let analyzer = ExactAnalyzer::new(
        CompareService::new(Off),
        CatalogService,
        ryo_operators::OperatorCatalogService::new(Off),
    );
    analyzer
        .collect_word_clauses(
            &plan,
            root,
            &dict,
            &FxHashMap::default(),
            &mut FxHashMap::default(),
            &mut FxHashSet::default(),
        )
        .items
        .len()
}

#[test]
fn shape_and_word_clauses_deduplicate_and_flag_unknown_terms() {
    let mut shapes = Vec::new();
    let mut shape_dedup = FxHashMap::default();
    let (kinds, fields) = ([NameText::from("alpha")], [NameText::from("body")]);
    let known = RawClause(Arc::new(BTreeSet::from([ClauseSpelling(Box::from(
        "k:alpha",
    ))])));
    let id_first = intern_shape_clause(&known, &kinds, &fields, &mut shapes, &mut shape_dedup);
    let id_second = intern_shape_clause(&known, &kinds, &fields, &mut shapes, &mut shape_dedup);
    assert_eq!(
        id_first, id_second,
        "identical shape clauses must share one deduplicated ClauseId"
    );
    let unknown = RawClause(Arc::new(BTreeSet::from([ClauseSpelling(Box::from(
        "k:missing",
    ))])));
    let id_unknown = intern_shape_clause(&unknown, &kinds, &fields, &mut shapes, &mut shape_dedup);
    assert_eq!(
        shapes.get(id_unknown.0).map(|clause| clause.has_unknown),
        Some(Presence::Present)
    );

    let mut dict = ryo_symbols::intern::service::layer(&FrozenDictionary::default());
    let (mut word_clauses, mut word_dedup) = (Vec::new(), FxHashMap::default());
    let raw_word = RawClause(Arc::new(BTreeSet::from([ClauseSpelling(Box::from(
        "token",
    ))])));
    let w1 = intern_word_clause(
        &raw_word,
        super::types::WordClauseOrigin::SourceText,
        &mut dict,
        &mut word_clauses,
        &mut word_dedup,
    );
    let w2 = intern_word_clause(
        &raw_word,
        super::types::WordClauseOrigin::SourceText,
        &mut dict,
        &mut word_clauses,
        &mut word_dedup,
    );
    assert_eq!(
        w1, w2,
        "identical word clauses must share one deduplicated ClauseId"
    );
}

#[test]
fn b1_antijoin_difference_and_worklist_ignore_right_and_step_words() {
    let base = OperatorCall::Base(RelationInput::from(0_u32));
    let right_glob = select_call(
        0,
        SelectedColumns::All,
        RowCondition::Tested(call_expr(Function::GlobAny, "text", "right_only").into()),
    );
    let anti = OperatorCall::Antijoin(AntijoinArguments {
        left: StepNumber::from(0),
        right: StepNumber::from(1),
        left_on: vec![col("id")],
        right_on: vec![col("id")],
    });
    let diff = OperatorCall::Difference(SetArguments {
        written_inputs: StepInputs(vec![StepNumber::from(0), StepNumber::from(1)]),
        left: StepNumber::from(0),
        right: StepNumber::from(1),
    });
    assert_eq!(
        clause_count(&[(&base, &[]), (&right_glob, &[0]), (&anti, &[0, 1])]),
        0
    );
    assert_eq!(
        clause_count(&[(&base, &[]), (&right_glob, &[0]), (&diff, &[0, 1])]),
        0
    );

    let edge_sel = select_call(
        1,
        SelectedColumns::Items(
            vec![
                SelectItem {
                    value: PlanExpression::Column(ExpressionColumn {
                        column: col("id"),
                        alias: SourceAlias::Unwritten,
                    }),
                    name: col("src"),
                },
                SelectItem {
                    value: PlanExpression::Column(ExpressionColumn {
                        column: col("id"),
                        alias: SourceAlias::Unwritten,
                    }),
                    name: col("dst"),
                },
                SelectItem {
                    value: PlanExpression::Number(PlanNumber::Whole(WholeNumber::from(0_i64))),
                    name: col("ord"),
                },
                SelectItem {
                    value: PlanExpression::Column(ExpressionColumn {
                        column: col("text"),
                        alias: SourceAlias::Unwritten,
                    }),
                    name: col("st"),
                },
            ]
            .into(),
        ),
        RowCondition::Every,
    );
    let work = OperatorCall::Worklist(WorklistArguments {
        from: StepNumber::from(0),
        edges: StepNumber::from(2),
        lattice: StepNumber::from(2),
        root: col("id"),
        state: col("text"),
        source: col("src"),
        destination: col("dst"),
        order: col("ord"),
        before: col("st"),
        output: col("reached"),
        after: col("st"),
        lower: col("st"),
        upper: col("st"),
        root_keys: Vec::new(),
        edge_keys: Vec::new(),
        written_inputs: StepInputs(vec![
            StepNumber::from(0),
            StepNumber::from(2),
            StepNumber::from(2),
        ]),
    });
    assert_eq!(
        clause_count(&[
            (&base, &[]),
            (&right_glob, &[0]),
            (&edge_sel, &[1]),
            (&work, &[0, 2, 2])
        ]),
        0,
        "B1: Worklist edge/lattice word must never become a required clause"
    );
}

#[test]
fn b2_word_clauses_only_for_wildcard_free_glob_on_proven_source_text() {
    let base = OperatorCall::Base(RelationInput::from(0_u32));
    for (func, col_name, lit) in [
        (Function::StartsWith, "text", "get"),
        (Function::EndsWith, "text", "Fn"),
        (Function::Matches, "text", "foo"),
        (Function::GlobAny, "text", "get*"),
        (Function::GlobAny, "kind", "function"),
    ] {
        let sel = select_call(
            0,
            SelectedColumns::All,
            RowCondition::Tested(call_expr(func, col_name, lit).into()),
        );
        assert_eq!(
            clause_count(&[(&base, &[]), (&sel, &[0])]),
            0,
            "B2: {func:?}({col_name}, {lit}) must not emit a whole-word prerequisite clause"
        );
    }

    let lower_call = select_call(
        0,
        SelectedColumns::Items(
            vec![SelectItem {
                value: PlanExpression::Call(FunctionCall {
                    function: Function::Lower,
                    arguments: vec![PlanExpression::Column(ExpressionColumn {
                        column: col("text"),
                        alias: SourceAlias::Unwritten,
                    })],
                }),
                name: col("ltext"),
            }]
            .into(),
        ),
        RowCondition::Every,
    );
    let derived_glob = select_call(
        1,
        SelectedColumns::All,
        RowCondition::Tested(call_expr(Function::GlobAny, "ltext", "foo").into()),
    );
    assert_eq!(
        clause_count(&[(&base, &[]), (&lower_call, &[0]), (&derived_glob, &[1])]),
        0,
        "B2: derived lower(text) glob must not emit a whole-word prerequisite clause"
    );

    let plain_glob = select_call(
        0,
        SelectedColumns::All,
        RowCondition::Tested(call_expr(Function::GlobAny, "text", "target_fn").into()),
    );
    assert_eq!(
        clause_count(&[(&base, &[]), (&plain_glob, &[0])]),
        1,
        "B2: wildcard-free GlobAny on unmodified SyntaxTree.text must emit one word clause"
    );
}

#[test]
fn a_missing_shape_leaves_word_projection_unasked_and_reads_no_facts() {
    let mut table = ClauseTable::default();
    let mut shape_dedup = FxHashMap::default();
    let mut word_dedup = FxHashMap::default();
    let mut dict = ryo_symbols::intern::service::layer(&FrozenDictionary::default());
    let kinds_vocab = [NameText::from("alpha"), NameText::from("beta")];
    let fields_vocab = [NameText::from("body")];

    let missing_shape = intern_shape_clause(
        &RawClause(Arc::new(BTreeSet::from([ClauseSpelling(Box::from(
            "k:beta",
        ))]))),
        &kinds_vocab,
        &fields_vocab,
        &mut table.shape_clauses,
        &mut shape_dedup,
    );
    let word_clause = intern_word_clause(
        &RawClause(Arc::new(BTreeSet::from([ClauseSpelling(Box::from(
            "target",
        ))]))),
        super::types::WordClauseOrigin::SourceText,
        &mut dict,
        &mut table.word_clauses,
        &mut word_dedup,
    );
    let binding = BindingNumber(Count::from(0_usize));
    let _old = table.by_binding.insert(
        binding,
        BindingClausePlan {
            unsatisfiable: UnsatisfiableFlag::Satisfiable,
            shape_clauses: vec![missing_shape].into_boxed_slice(),
            word_clauses: vec![word_clause].into_boxed_slice(),
            crossings: Box::new([]),
            early_retire: EarlyRetireEligibility::Eligible,
            cut: CutStatus::FileLocal,
            filled_reads: Box::new([]),
            has_late_reads: Presence::Absent,
        },
    );
    let screens = Screens {
        program: WitnessProgram::empty(),
        clauses: table,
        asked_first: Box::new([]),
        tree_needs: FxHashMap::default(),
        word_intern_bindings: FxHashSet::default(),
        requirement_programs: Count::from(0_usize),
    };
    let word_zero = CellWord::from(10_u64);
    let file = counting_file(
        build_tree(&[0_u16], &[0_u16]),
        Completeness {
            kinds: ProjectionCoverage::Complete,
            fields: ProjectionCoverage::Complete,
            words: ProjectionCoverage::Complete,
        },
        core::slice::from_ref(&word_zero),
    );
    let service = ClausesService::new(Off);
    let mut scratch = ScreenScratch::default();
    let mut verdicts = [Verdict::Run];
    service.contents(&screens, &[binding], &file, &mut scratch, &mut verdicts);
    assert_eq!(
        verdicts,
        [Verdict::Skip],
        "missing shape under complete coverage must retire eligible binding as Skip"
    );
    assert_eq!(
        file.words_asked.load(Ordering::SeqCst),
        0_usize,
        "missing shape must leave word projection unasked"
    );
    assert_eq!(
        file.facts_asked.load(Ordering::SeqCst)
            + file.rows_known_asked.load(Ordering::SeqCst)
            + file.any_word_asked.load(Ordering::SeqCst),
        0_usize,
        "contents pass must never call facts, rows_known, or any_word"
    );
}

#[test]
fn incomplete_alternatives_cannot_prove_absence_and_sparse_field_codes_work() {
    let mut table = ClauseTable::default();
    let mut shape_dedup = FxHashMap::default();
    let kinds_vocab = [NameText::from("left")];
    let mut fields_vocab = vec![NameText::from("pad"); 301_usize];
    if let Some(slot) = fields_vocab.get_mut(300_usize) {
        *slot = NameText::from("sparse_field");
    }
    let alt_clause = intern_shape_clause(
        &RawClause(Arc::new(BTreeSet::from([
            ClauseSpelling(Box::from("k:left")),
            ClauseSpelling(Box::from("f:sparse_field")),
        ]))),
        &kinds_vocab,
        &fields_vocab,
        &mut table.shape_clauses,
        &mut shape_dedup,
    );
    let binding = BindingNumber(Count::from(1_usize));
    let _old = table.by_binding.insert(
        binding,
        BindingClausePlan {
            unsatisfiable: UnsatisfiableFlag::Satisfiable,
            shape_clauses: vec![alt_clause].into_boxed_slice(),
            word_clauses: Box::new([]),
            crossings: Box::new([]),
            early_retire: EarlyRetireEligibility::Eligible,
            cut: CutStatus::FileLocal,
            filled_reads: Box::new([]),
            has_late_reads: Presence::Absent,
        },
    );
    let screens = Screens {
        program: WitnessProgram::empty(),
        clauses: table,
        asked_first: Box::new([]),
        tree_needs: FxHashMap::default(),
        word_intern_bindings: FxHashSet::default(),
        requirement_programs: Count::from(0_usize),
    };
    let arena = Bump::new();
    let field_words = arena.alloc_slice_fill_with(301_usize, |idx| {
        CellWord::from(u64::try_from(idx).unwrap_or(0_u64))
    });
    let partial_file = counting_file(
        build_tree(&[1_u16], &[0_u16]),
        Completeness {
            kinds: ProjectionCoverage::Complete,
            fields: ProjectionCoverage::Partial,
            words: ProjectionCoverage::Complete,
        },
        field_words,
    );
    let service = ClausesService::new(Off);
    let mut scratch = ScreenScratch::default();
    let mut verdicts = [Verdict::Run];
    service.contents(
        &screens,
        &[binding],
        &partial_file,
        &mut scratch,
        &mut verdicts,
    );
    assert_eq!(
        verdicts,
        [Verdict::Run],
        "incomplete field alternative must not prove absence"
    );

    let sparse_file = counting_file(
        build_tree(&[1_u16], &[300_u16]),
        Completeness {
            kinds: ProjectionCoverage::Complete,
            fields: ProjectionCoverage::Complete,
            words: ProjectionCoverage::Complete,
        },
        field_words,
    );
    service.contents(
        &screens,
        &[binding],
        &sparse_file,
        &mut scratch,
        &mut verdicts,
    );
    assert_eq!(
        verdicts,
        [Verdict::Run],
        "sparse field code 300 outside dense prefix must satisfy clause"
    );
}

#[test]
fn cut_bindings_are_never_skipped_by_contents() {
    let binding = BindingNumber(Count::from(1_usize));
    let rel = CatalogService.all().first().copied();
    let mut cut_table = ClauseTable::default();
    let _old = cut_table.by_binding.insert(
        binding,
        BindingClausePlan {
            unsatisfiable: UnsatisfiableFlag::Unsatisfiable,
            shape_clauses: Box::new([]),
            word_clauses: Box::new([]),
            crossings: Box::new([]),
            early_retire: EarlyRetireEligibility::Eligible,
            cut: CutStatus::ProjectOnly,
            filled_reads: rel.into_iter().collect(),
            has_late_reads: Presence::Absent,
        },
    );
    let cut_screens = Screens {
        program: WitnessProgram::empty(),
        clauses: cut_table,
        asked_first: Box::new([]),
        tree_needs: FxHashMap::default(),
        word_intern_bindings: FxHashSet::default(),
        requirement_programs: Count::from(0_usize),
    };
    let file = counting_file(
        build_tree(&[1_u16], &[0_u16]),
        Completeness {
            kinds: ProjectionCoverage::Complete,
            fields: ProjectionCoverage::Complete,
            words: ProjectionCoverage::Complete,
        },
        &[],
    );
    let service = ClausesService::new(Off);
    let mut scratch = ScreenScratch::default();
    let mut verdicts = [Verdict::Run];
    service.contents(&cut_screens, &[binding], &file, &mut scratch, &mut verdicts);
    assert_eq!(
        verdicts,
        [Verdict::Run],
        "cut binding must never be skipped by contents"
    );
}

#[test]
fn file_local_binding_with_filled_reads_retires_early_on_whole_parse_and_defers_on_recovered() {
    use super::service::bind_clause_atoms;
    use super::types::{
        ClauseList, DerivedBindingRequirements, DerivedRequirements, RuleRequirements,
    };
    use crate::screen::types::ScreenTarget;
    use ryo_operators::{OperatorCatalogService, RuleOrdinal};
    use ryo_plan::RuleCut;
    use ryo_programs::{BindEntry, BoundEmit, BoundRule, FilledRead, RuleReads};

    let binding = BindingNumber(Count::from(0_usize));
    let rel = *CatalogService
        .all()
        .first()
        .expect("catalog has at least one relation");
    let bound = ryo_programs::bound_programs(
        PreparedProgram::default(),
        ryo_plan::lower::service::step_nodes(std::collections::BTreeMap::new()),
        Vec::new(),
        vec![BindEntry {
            rule: RuleOrdinal::from(0_u32),
            binding,
            result: Ok(BoundRule {
                emit: BoundEmit {
                    node: PlanNodeId::from(0_u32),
                    subject: ColumnNumber::from(0_u32),
                    key: Box::new([]),
                },
                cut: RuleCut::FileLocal,
                reads: RuleReads {
                    filled: Box::new([FilledRead {
                        relation: rel,
                        demand: ryo_operators::Demand::Exists,
                    }]),
                    declared: Box::new([]),
                    tree: Box::new([]),
                    hosted: Box::new([]),
                },
                crossings: Box::new([]),
            }),
        }],
    );
    let _op_cat = OperatorCatalogService::new(Off);
    let derived = DerivedRequirements {
        entries: vec![DerivedBindingRequirements {
            binding,
            requirements: Arc::new(RuleRequirements {
                unsatisfiable: UnsatisfiableFlag::Unsatisfiable,
                shape: ClauseList::default(),
                words: ClauseList::default(),
                word_origin: super::types::WordClauseOrigin::SourceText,
            }),
            crossing_requirements: Box::new([]),
        }],
        insertions: Count::from(0_usize),
    };
    let mut dict = ryo_symbols::intern::service::layer(&FrozenDictionary::default());
    let prepared = bind_clause_atoms(&derived, &bound, ScreenTarget::Unclaimed, &mut dict);
    let plan = prepared
        .table
        .by_binding
        .get(&binding)
        .expect("binding clause plan");
    assert_eq!(
        plan.early_retire,
        EarlyRetireEligibility::Eligible,
        "FileLocal binding with filled reads and no late reads must be eligible for early retire"
    );
    let screens = Screens {
        program: WitnessProgram::empty(),
        clauses: prepared.table,
        asked_first: Box::new([]),
        tree_needs: FxHashMap::default(),
        word_intern_bindings: FxHashSet::default(),
        requirement_programs: Count::from(0_usize),
    };
    let whole_file = counting_file(
        build_tree(&[1_u16], &[0_u16]),
        Completeness {
            kinds: ProjectionCoverage::Complete,
            fields: ProjectionCoverage::Complete,
            words: ProjectionCoverage::Complete,
        },
        &[],
    );
    let service = ClausesService::new(Off);
    let mut scratch = ScreenScratch::default();
    let mut verdicts = [Verdict::Run];
    service.contents(
        &screens,
        &[binding],
        &whole_file,
        &mut scratch,
        &mut verdicts,
    );
    assert_eq!(
        verdicts,
        [Verdict::Skip],
        "eligible FileLocal binding with filled reads must retire to Skip in contents on Whole parse"
    );
}

#[test]
fn file_local_binding_with_hosted_reads_only_retires_early_on_whole_parse() {
    use super::service::bind_clause_atoms;
    use super::types::{
        ClauseList, DerivedBindingRequirements, DerivedRequirements, RuleRequirements,
    };
    use crate::screen::types::ScreenTarget;
    use ryo_operators::{HostedNumber, PlanNodeId, PreparedProgram, RuleOrdinal};
    use ryo_plan::RuleCut;
    use ryo_programs::{BindEntry, BoundEmit, BoundRule, RuleReads};
    use ryo_table::ColumnNumber;

    let binding = BindingNumber(Count::from(0_usize));
    let bound = ryo_programs::bound_programs(
        PreparedProgram::default(),
        ryo_plan::lower::service::step_nodes(std::collections::BTreeMap::new()),
        Vec::new(),
        vec![BindEntry {
            rule: RuleOrdinal::from(0_u32),
            binding,
            result: Ok(BoundRule {
                emit: BoundEmit {
                    node: PlanNodeId::from(0_u32),
                    subject: ColumnNumber::from(0_u32),
                    key: Box::new([]),
                },
                cut: RuleCut::FileLocal,
                reads: RuleReads {
                    filled: Box::new([]),
                    declared: Box::new([]),
                    tree: Box::new([]),
                    hosted: Box::new([HostedNumber::from(0_u32)]),
                },
                crossings: Box::new([]),
            }),
        }],
    );
    let derived = DerivedRequirements {
        entries: vec![DerivedBindingRequirements {
            binding,
            requirements: Arc::new(RuleRequirements {
                unsatisfiable: UnsatisfiableFlag::Unsatisfiable,
                shape: ClauseList::default(),
                words: ClauseList::default(),
                word_origin: super::types::WordClauseOrigin::SourceText,
            }),
            crossing_requirements: Box::new([]),
        }],
        insertions: Count::from(0_usize),
    };
    let mut dict = ryo_symbols::intern::service::layer(&FrozenDictionary::default());
    let prepared = bind_clause_atoms(&derived, &bound, ScreenTarget::Unclaimed, &mut dict);
    let plan = prepared
        .table
        .by_binding
        .get(&binding)
        .expect("binding clause plan");
    assert_eq!(
        plan.early_retire,
        EarlyRetireEligibility::Eligible,
        "FileLocal binding with hosted reads and no declared reads must be eligible for early retire"
    );
    assert_eq!(
        plan.has_late_reads,
        Presence::Present,
        "has_late_reads must stay Present for Recovered-parse DeferredEmpty safety"
    );
    let screens = Screens {
        program: WitnessProgram::empty(),
        clauses: prepared.table,
        asked_first: Box::new([]),
        tree_needs: FxHashMap::default(),
        word_intern_bindings: FxHashSet::default(),
        requirement_programs: Count::from(0_usize),
    };
    let whole_file = counting_file(
        build_tree(&[1_u16], &[0_u16]),
        Completeness {
            kinds: ProjectionCoverage::Complete,
            fields: ProjectionCoverage::Complete,
            words: ProjectionCoverage::Complete,
        },
        &[],
    );
    let service = ClausesService::new(Off);
    let mut scratch = ScreenScratch::default();
    let mut verdicts = [Verdict::Run];
    service.contents(
        &screens,
        &[binding],
        &whole_file,
        &mut scratch,
        &mut verdicts,
    );
    assert_eq!(
        verdicts,
        [Verdict::Skip],
        "hosted-only FileLocal binding must retire to Skip in contents on Whole parse"
    );
}

#[test]
fn either_preserves_shared_clauses_and_disjoins_differing_pair() {
    use super::types::ClauseList;

    let make = |items: &[&str]| {
        let mut set = BTreeSet::new();
        for &item in items {
            let _inserted = set.insert(ClauseSpelling(Box::from(item)));
        }
        RawClause(Arc::new(set))
    };

    let mut left = ClauseList::default();
    left.include(&ClauseList::singleton(make(&["shared"])));
    left.include(&ClauseList::singleton(make(&["alpha"])));

    let mut right = ClauseList::default();
    right.include(&ClauseList::singleton(make(&["shared"])));
    right.include(&ClauseList::singleton(make(&["beta"])));

    let merged = left.either(&right);
    let rendered: Vec<Vec<String>> = merged
        .items
        .iter()
        .map(|clause| clause.0.iter().map(|word| word.0.to_string()).collect())
        .collect();
    assert_eq!(
        rendered,
        vec![
            vec!["shared".to_owned()],
            vec!["alpha".to_owned(), "beta".to_owned()],
        ],
        "either must keep every shared clause and disjoin the smallest differing pair"
    );
}

#[test]
fn fact_column_word_clause_bypasses_exclusion_on_non_ascii_bare_word_file() {
    use super::types::{BoundWordClause, WordClauseOrigin};
    use crate::screen::types::NonAsciiBareWord;

    let binding = BindingNumber(Count::from(0_usize));
    let mut table = ClauseTable::default();
    let word_id = TextId::from(7_u32);
    let fact_clause_id = super::types::ClauseId(0);
    table.word_clauses.push(BoundWordClause {
        id: fact_clause_id,
        words: Box::new([word_id]),
        has_unknown: Presence::Absent,
        origin: WordClauseOrigin::FactColumn,
    });
    let _old = table.by_binding.insert(
        binding,
        BindingClausePlan {
            unsatisfiable: UnsatisfiableFlag::Satisfiable,
            cut: CutStatus::FileLocal,
            early_retire: EarlyRetireEligibility::Eligible,
            has_late_reads: Presence::Absent,
            shape_clauses: Box::new([]),
            word_clauses: Box::new([fact_clause_id]),
            crossings: Box::new([]),
            filled_reads: Box::new([]),
        },
    );
    let screens = Screens {
        program: WitnessProgram::empty(),
        clauses: table,
        asked_first: Box::new([]),
        tree_needs: FxHashMap::default(),
        word_intern_bindings: FxHashSet::default(),
        requirement_programs: Count::from(0_usize),
    };
    let file = counting_file(
        build_tree(&[1_u16], &[0_u16]),
        Completeness {
            kinds: ProjectionCoverage::Complete,
            fields: ProjectionCoverage::Complete,
            words: ProjectionCoverage::Complete,
        },
        &[],
    );
    let service = ClausesService::new(Off);

    // Pure ASCII file: FactColumn word clause excludes the binding.
    let mut ascii_scratch = ScreenScratch::default();
    let mut ascii_verdicts = [Verdict::Run];
    service.contents(
        &screens,
        &[binding],
        &file,
        &mut ascii_scratch,
        &mut ascii_verdicts,
    );
    assert_eq!(ascii_verdicts, [Verdict::Skip]);

    // File with a non-ASCII bare identifier token (e.g. NFKC-normalized fullwidth `ｅｖａｌ`):
    // FactColumn word clause must conservatively NOT exclude the binding.
    let mut non_ascii_scratch = ScreenScratch {
        non_ascii_bare_word: NonAsciiBareWord::Present,
        ..ScreenScratch::default()
    };
    let mut non_ascii_verdicts = [Verdict::Run];
    service.contents(
        &screens,
        &[binding],
        &file,
        &mut non_ascii_scratch,
        &mut non_ascii_verdicts,
    );
    assert_eq!(non_ascii_verdicts, [Verdict::Run]);
}

fn split_clause_plan(crossings: Box<[super::types::CrossingClausePlan]>) -> BindingClausePlan {
    BindingClausePlan {
        unsatisfiable: UnsatisfiableFlag::Satisfiable,
        shape_clauses: Box::new([]),
        word_clauses: Box::new([]),
        crossings,
        early_retire: EarlyRetireEligibility::Deferred,
        cut: CutStatus::Split,
        filled_reads: Box::new([]),
        has_late_reads: Presence::Absent,
    }
}

#[test]
fn split_binding_defers_exclusion_only_when_every_crossing_is_proved_empty() {
    use super::types::CrossingClausePlan;

    let mut table = ClauseTable::default();
    let mut shape_dedup = FxHashMap::default();
    let kinds_vocab = [
        NameText::from("present"),
        NameText::from("missing_a"),
        NameText::from("missing_b"),
    ];
    let mut intern_kind = |name: &str| {
        intern_shape_clause(
            &RawClause(Arc::new(BTreeSet::from([ClauseSpelling(Box::from(name))]))),
            &kinds_vocab,
            &[],
            &mut table.shape_clauses,
            &mut shape_dedup,
        )
    };
    let present_shape = intern_kind("k:present");
    let missing_a = intern_kind("k:missing_a");
    let missing_b = intern_kind("k:missing_b");
    let crossing_of = |shape| CrossingClausePlan {
        unsatisfiable: UnsatisfiableFlag::Satisfiable,
        shape_clauses: Box::new([shape]),
        word_clauses: Box::new([]),
    };

    let b_all_empty = BindingNumber(Count::from(0_usize));
    let b_one_alive = BindingNumber(Count::from(1_usize));
    let b_unconstrained = BindingNumber(Count::from(2_usize));
    let _old_empty = table.by_binding.insert(
        b_all_empty,
        split_clause_plan(Box::new([crossing_of(missing_a), crossing_of(missing_b)])),
    );
    let _old_alive = table.by_binding.insert(
        b_one_alive,
        split_clause_plan(Box::new([
            crossing_of(missing_a),
            crossing_of(present_shape),
        ])),
    );
    let _old_unc = table
        .by_binding
        .insert(b_unconstrained, split_clause_plan(Box::new([])));

    let screens = Screens {
        program: WitnessProgram::empty(),
        clauses: table,
        asked_first: Box::new([]),
        tree_needs: FxHashMap::default(),
        word_intern_bindings: FxHashSet::default(),
        requirement_programs: Count::from(0_usize),
    };
    let file = counting_file(
        build_tree(&[0_u16], &[0_u16]),
        Completeness {
            kinds: ProjectionCoverage::Complete,
            fields: ProjectionCoverage::Complete,
            words: ProjectionCoverage::Complete,
        },
        &[],
    );
    let service = ClausesService::new(Off);
    let mut scratch = ScreenScratch::default();
    let bindings = [b_all_empty, b_one_alive, b_unconstrained];
    let mut verdicts = [Verdict::Run; 3_usize];
    service.contents(&screens, &bindings, &file, &mut scratch, &mut verdicts);
    assert_eq!(verdicts, [Verdict::Run; 3_usize]);
    assert_eq!(scratch.is_deferred_excluded(b_all_empty), Presence::Present);
    assert_eq!(scratch.is_deferred_excluded(b_one_alive), Presence::Absent);
    assert_eq!(
        scratch.is_deferred_excluded(b_unconstrained),
        Presence::Absent
    );
}
