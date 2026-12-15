//! Deterministic seeded Shield A differential oracle for syntax prefix execution comparing
//! fused single-pass prefix ON vs baseline `RunService` OFF over synthetic `FileTree` + UTF-8 inputs.
#![cfg(test)]

use crate::compare::types::{
    Comparator, ExpressionColumn, ExpressionPair, Function, FunctionCall, PlanConstant,
    PlanExpression, RowComparison, SourceAlias,
};
use crate::operands::types::{
    CountMark, OptionalColumn, ProbeMark, RowCondition, SelectItem, SelectSource, SelectedColumns,
};
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::{
    AntijoinArguments, OperatorCall, ProjectArguments, SelectArguments, SourceMatchesArguments,
};
use crate::prepare::interface::Prepare as _;
use crate::prepare::service::{self as preparing, PrepareService};
use crate::prepare::types::{
    LogicalNode, PlanInput, PlanInputList, PreparedProgram, StepScope, TreeForm, TreeInput,
};
use crate::run::concepts::prefix::constants::SOFT_CAP_PREFIX_HITS;
use crate::run::concepts::prefix::service::{
    PrefixService, activate_root, begin_active_selection, compiled_matcher_count,
    compiled_node_count, has_matchers,
};
use crate::run::concepts::resources::interface::Resources;
use crate::run::concepts::resources::types::OpenFileBytes;
use crate::run::interface::{PlanInputs, RenderRows, Run as _};
use crate::run::service::{
    RunService, ended, release_frame_nodes, rows, set_coloring, table, with_restricted_frame,
};
use crate::run::types::{
    ColoringFingerprint, FactRows, FieldWords, FrameColoring, FrameSlot, HeldRows, NativeExtent,
    NodeRows, NodeTable, PrefixPassInput, RunPhase, SlotColoring, TextCarriage,
};
use crate::steps::types::PlanNodeId;
use crate::stops::service::StopsService;
use crate::test_tables::{Store, TestTable};
use crate::test_worker as builder;
use instrumentation::Off;
use ryo_relations::catalog::types::Relation;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::{
    intern::{interface::InternServicePort as _, types::Dictionary},
    lookup::{
        interface::LookupServicePort as _,
        types::{FrozenDictionary, TextBytes},
    },
};
use ryo_table::{CellKind, CellWord, ColumnName, ColumnNumber, Count, Offset, Shape, ShapeColumn};
use ryo_tree::{EmbeddedMapping, EmbeddedText, FileTree, Presence, TreeWrite as _};
use ryo_tree::{FileTreeFactory, FileTrees as _};
use std::sync::Arc;

/// Deterministic xorshift64 seed for the prefix differential oracle.
const SEED: u64 = 0x5EED_C3B0_2026_0001;

/// Synthetic grammar kinds (`0..=5`).
const KINDS: &[&str] = &[
    "root",
    "ident",
    "invoke",
    "literal",
    "note",
    "embedded_ident",
];

/// Synthetic token spellings exercised across predicates.
const SPELLINGS: &[&str] = &[
    "eval",
    "exec",
    "foo_bar",
    "foo_baz",
    "bar_end",
    "pre_eval",
    "MARKER: fix",
    "ALERT: now",
    "hello_world",
    "decoded_secret",
    "",
];

/// Minimal deterministic xorshift64 PRNG.
#[derive(Clone, Copy)]
struct Rng(u64);

impl Rng {
    /// Advance and return the next 64-bit word.
    const fn next_u64(&mut self) -> u64 {
        let mut word = self.0;
        word ^= word << 13_u32;
        word ^= word >> 7_u32;
        word ^= word << 17_u32;
        self.0 = word;
        word
    }

    /// Return a uniformly reduced index in `0..bound`.
    fn pick(&mut self, bound: usize) -> usize {
        if bound <= 1 {
            return 0;
        }
        usize::try_from(self.next_u64() % u64::try_from(bound).unwrap()).unwrap()
    }
}

/// Minimal no-op renderer for synthetic resources.
struct NoopRender;

impl RenderRows for NoopRender {
    fn render<'a>(
        &mut self,
        requests: impl Iterator<Item = crate::RenderRequest<'a>>,
        mut each: impl FnMut(crate::RenderOutcome) -> Result<(), OperatorFault>,
    ) -> Result<(), OperatorFault> {
        for _ in requests {
            each(crate::RenderOutcome::NotApplicable)?;
        }
        Ok(())
    }
}

/// Minimal `Resources` wrapper holding a synthetic source buffer and dictionary.
struct SynthResources<Words> {
    /// Injected word operations.
    dictionaries: Words,
    /// Raw UTF-8 source bytes.
    source: Vec<u8>,
    /// Mutable symbol dictionary.
    symbols: Dictionary,
}

impl<Words: ryo_symbols::intern::interface::InternServicePort> Resources for SynthResources<Words> {
    fn find_word(&self, text: TextBytes<'_>) -> ryo_symbols::lookup::types::TextLookup {
        self.dictionaries.find(&self.symbols, text)
    }
    fn intern_word(&mut self, text: TextBytes<'_>) -> ryo_symbols::lookup::types::TextId {
        self.dictionaries.intern(&mut self.symbols, text)
    }
    fn words(&self) -> &Dictionary {
        &self.symbols
    }

    type Instruments = Off;
    type Render<'a> = NoopRender;
    fn symbols(&mut self) -> &mut Dictionary {
        &mut self.symbols
    }
    fn path(&self, _file: CellWord) -> TextBytes<'_> {
        b"sample.src".as_slice().into()
    }
    fn capture_path(&self, _file: CellWord) -> Result<crate::CapturePath, OperatorFault> {
        Ok(crate::capture_path(Arc::from(std::path::Path::new(
            "sample.src",
        ))))
    }
    fn absent_word(&self) -> ryo_symbols::lookup::types::TextId {
        ryo_symbols::lookup::types::TextId::from(0_u32)
    }
    fn source(&self) -> OpenFileBytes<'_> {
        self.source.as_slice().into()
    }
    fn renderer(&mut self) -> Self::Render<'_> {
        NoopRender
    }
}

/// Minimal `PlanInputs` backed by a real `FileTree` plus optional filled fallback table.
struct SynthInputs<'a> {
    /// Finished syntax tree.
    tree: &'a FileTree<Off>,
    /// Open file word.
    file: CellWord,
    /// Dictionary words indexed by `KindBits`.
    kind_words: &'a [CellWord],
    /// Per-kind text carriage flags.
    text_kinds: &'a [TextCarriage],
    /// Native extent returned for `RelationInput(0)`.
    extent: NativeExtent,
    /// Optional filled tables indexed by relation ordinal.
    filled: Vec<TestTable>,
}

impl PlanInputs<Store> for SynthInputs<'_> {
    type Instruments = Off;
    type Tree = FileTree<Off>;
    fn tree(&self) -> &Self::Tree {
        self.tree
    }
    fn phase(&self) -> RunPhase<'_> {
        RunPhase::File(self.file)
    }
    fn kind_words(&self) -> &[CellWord] {
        self.kind_words
    }
    fn field_words(&self) -> FieldWords<'_> {
        FieldWords::Fixed(&[])
    }
    fn native_extent(&self, relation: crate::RelationInput) -> NativeExtent {
        if u32::from(relation) == 0 {
            self.extent
        } else {
            NativeExtent::Filled
        }
    }
    fn text_kinds(&self) -> &[TextCarriage] {
        self.text_kinds
    }
    fn fill(
        &mut self,
        _relation: crate::RelationInput,
        _demand: &crate::Demand,
        _buffers: &mut crate::FileBuffers<Store>,
        _symbols: &mut Dictionary,
    ) -> Result<(), OperatorFault> {
        Ok(())
    }
    fn facts(&self, relation: crate::RelationInput) -> FactRows<TestTable> {
        match self
            .filled
            .get(usize::try_from(u32::from(relation)).unwrap())
        {
            Some(tbl) => FactRows::Lent(tbl.clone()),
            None => FactRows::Refused(OperatorFault::MissingInput),
        }
    }
    fn frontier(&self, _place: crate::FrontierPlace) -> HeldRows<TestTable> {
        HeldRows::Withheld(crate::WithheldInput::from(0_u32))
    }
    fn hosted(&self, _number: crate::HostedNumber) -> HeldRows<TestTable> {
        HeldRows::Withheld(crate::WithheldInput::from(0_u32))
    }
    fn supplied(&self, _number: crate::InputNumber) -> HeldRows<TestTable> {
        HeldRows::Withheld(crate::WithheldInput::from(0_u32))
    }
    fn observation(&self, _place: crate::BoundObservationPlace) -> HeldRows<TestTable> {
        HeldRows::Withheld(crate::WithheldInput::from(0_u32))
    }
}

/// Bundled context for parity assertion between prefix ON and baseline OFF.
struct ParityRun<'a> {
    /// Compiled program under test.
    program: &'a PreparedProgram,
    /// Root plan node evaluated.
    root: PlanNodeId,
    /// Synthetic syntax tree.
    tree: &'a FileTree<Off>,
    /// Synthetic source bytes.
    source: &'a [u8],
    /// Frozen base dictionary.
    base_dict: &'a FrozenDictionary,
    /// Kind words indexed by `KindBits`.
    kind_words: &'a [CellWord],
    /// Text carriage flags indexed by `KindBits`.
    text_kinds: &'a [TextCarriage],
    /// Active native extent for `RelationInput(0)`.
    extent: NativeExtent,
    /// Optional antijoin right-hand table for `RelationInput(1)`.
    antijoin_table: Option<&'a TestTable>,
}

/// Coverage counters verified across the 300-plan differential sweep.
#[derive(Default)]
struct OracleCoverage {
    /// Plans containing at least one compiled syntax prefix matcher.
    compiled: usize,
    /// Plans returning non-empty rows.
    non_empty: usize,
    /// Plans returning empty rows.
    empty: usize,
    /// Plans raising an operator fault identically on both paths.
    faults: usize,
    /// Embedded-segment cases evaluated under `Own`.
    embedded_own: usize,
    /// Embedded-segment cases evaluated under `Whole`.
    embedded_whole: usize,
    /// Plans exercising `SourceMatches` / existential `Project(SourceMatches)`.
    source_matches: usize,
    /// Plans exercising deduplicating `Project` without `id`.
    dedup_project: usize,
}

/// Build the 5-column `TreeForm::Elements` schema.
fn elements_shape() -> Shape {
    Shape::from(vec![
        ShapeColumn {
            name: ColumnName::from("id".to_owned()),
            kind: CellKind::Node,
        },
        ShapeColumn {
            name: ColumnName::from("kind".to_owned()),
            kind: CellKind::Symbol,
        },
        ShapeColumn {
            name: ColumnName::from("text".to_owned()),
            kind: CellKind::Symbol,
        },
        ShapeColumn {
            name: ColumnName::from("file".to_owned()),
            kind: CellKind::File,
        },
        ShapeColumn {
            name: ColumnName::from("span".to_owned()),
            kind: CellKind::Span,
        },
    ])
}

/// Build the 4-column `TreeForm::Elements` schema omitting `text`.
fn elements_no_text_shape() -> Shape {
    Shape::from(vec![
        ShapeColumn {
            name: ColumnName::from("id".to_owned()),
            kind: CellKind::Node,
        },
        ShapeColumn {
            name: ColumnName::from("kind".to_owned()),
            kind: CellKind::Symbol,
        },
        ShapeColumn {
            name: ColumnName::from("file".to_owned()),
            kind: CellKind::File,
        },
        ShapeColumn {
            name: ColumnName::from("span".to_owned()),
            kind: CellKind::Span,
        },
    ])
}

/// Intern fixed synthetic kind words into `dict` and return a store-backed vocabulary table.
fn intern_kind_words(dict: &mut Dictionary) -> TestTable {
    let fixture_words = ryo_symbols::factory::new(Off);
    TestTable::vocabulary(KINDS.iter().map(|&name| {
        CellWord::from(u64::from(u32::from(
            fixture_words.intern(dict, name.as_bytes().into()),
        )))
    }))
}

/// Build a synthetic `FileTree` + UTF-8 source buffer with optional decoded tokens, embedded
/// segments, `NO_SPAN`, and out-of-bounds spans.
fn build_synthetic_tree(
    rng: &mut Rng,
    with_embedded: bool,
    inject_bad_span: bool,
    inject_no_span: bool,
) -> (FileTree<Off>, Vec<u8>) {
    let mut source = Vec::new();
    let mut tree = FileTreeFactory::new(Off).empty();
    let mut spans = Vec::new();
    for &sp in SPELLINGS {
        let start = u32::try_from(source.len()).unwrap();
        source.extend_from_slice(sp.as_bytes());
        let end = u32::try_from(source.len()).unwrap();
        source.push(b'\n');
        spans.push((start, end));
    }
    let total_end = u32::try_from(source.len()).unwrap();
    let mut sink = ryo_tree::tree_write::service::writer(&mut tree, Count::from(32_usize));
    sink.enter_node(0_u16.into(), 0_u16.into(), Offset::from(0));
    let own_count = 6 + rng.pick(12);
    for idx in 0..own_count {
        let kind = u16::try_from(1 + rng.pick(4)).unwrap();
        let (start, end) = if inject_bad_span && idx == own_count / 2 {
            (total_end + 5, total_end + 12)
        } else if inject_no_span && idx == own_count / 3 {
            (
                u32::from(ryo_table::NO_SPAN.start),
                u32::from(ryo_table::NO_SPAN.end),
            )
        } else {
            spans[rng.pick(spans.len())]
        };
        if kind == 3 && rng.pick(2) == 0 && !inject_bad_span {
            let decoded = SPELLINGS[rng.pick(SPELLINGS.len())];
            sink.decoded_token(
                kind.into(),
                0_u16.into(),
                Offset::from(start),
                Offset::from(end),
                decoded.into(),
            );
        } else {
            sink.token(
                kind.into(),
                0_u16.into(),
                Offset::from(start),
                Offset::from(end),
            );
        }
    }
    sink.leave_node(Offset::from(total_end));
    if with_embedded {
        let embedded_text = std::str::from_utf8(&source).unwrap_or("");
        let _root = sink.embed(
            0_u32.into(),
            EmbeddedText {
                text: embedded_text.into(),
                mapping: EmbeddedMapping::Exact(Offset::from(0)),
            },
        );
        sink.enter_node(0_u16.into(), 0_u16.into(), Offset::from(0));
        let emb_count = 2 + rng.pick(5);
        for _ in 0..emb_count {
            let kind = u16::try_from(1 + rng.pick(5)).unwrap();
            let (start, end) = spans[rng.pick(spans.len())];
            if kind == 5 || rng.pick(3) == 0 {
                let decoded = SPELLINGS[rng.pick(SPELLINGS.len())];
                sink.decoded_token(
                    kind.into(),
                    0_u16.into(),
                    Offset::from(start),
                    Offset::from(end),
                    decoded.into(),
                );
            } else {
                sink.token(
                    kind.into(),
                    0_u16.into(),
                    Offset::from(start),
                    Offset::from(end),
                );
            }
        }
        sink.leave_node(Offset::from(total_end));
    }
    let _done = ryo_tree::tree_write::service::finished(&mut sink);
    (tree, source)
}

/// Column expression helper.
fn col(name: &str) -> PlanExpression {
    PlanExpression::Column(ExpressionColumn {
        column: ColumnName::from(name.to_owned()),
        alias: SourceAlias::Unwritten,
    })
}

/// Text literal expression helper.
fn lit(text: &str) -> PlanExpression {
    PlanExpression::Literal(PlanConstant::Text(text.to_owned().into()))
}

/// Comparison expression helper.
fn cmp(op: Comparator, left: PlanExpression, right: PlanExpression) -> PlanExpression {
    PlanExpression::Compare(RowComparison {
        comparator: op,
        left: Box::new(left),
        right: Box::new(right),
    })
}

/// Scalar function call helper.
fn call_fn(function: Function, args: Vec<PlanExpression>) -> PlanExpression {
    PlanExpression::Call(FunctionCall {
        function,
        arguments: args,
    })
}

/// Build a randomized single-node `Select` condition combining kind constraints and byte predicates.
fn random_condition(rng: &mut Rng, kind_pool: &[&str]) -> PlanExpression {
    let kind_expr = match rng.pick(4) {
        0 => cmp(
            Comparator::Equal,
            col("kind"),
            lit(kind_pool[rng.pick(kind_pool.len())]),
        ),
        1 => {
            let first = kind_pool[rng.pick(kind_pool.len())];
            let second = kind_pool[rng.pick(kind_pool.len())];
            PlanExpression::In(ExpressionPair {
                left: Box::new(col("kind")),
                right: Box::new(PlanExpression::List(vec![lit(first), lit(second)])),
            })
        }
        2 => {
            let first = kind_pool[rng.pick(kind_pool.len())];
            let second = kind_pool[rng.pick(kind_pool.len())];
            PlanExpression::Or(ExpressionPair {
                left: Box::new(cmp(Comparator::Equal, col("kind"), lit(first))),
                right: Box::new(cmp(Comparator::Equal, col("kind"), lit(second))),
            })
        }
        _ => {
            let first = kind_pool[rng.pick(kind_pool.len())];
            let second = kind_pool[rng.pick(kind_pool.len())];
            let excluded = kind_pool[rng.pick(kind_pool.len())];
            PlanExpression::And(ExpressionPair {
                left: Box::new(PlanExpression::In(ExpressionPair {
                    left: Box::new(col("kind")),
                    right: Box::new(PlanExpression::List(vec![lit(first), lit(second)])),
                })),
                right: Box::new(cmp(Comparator::NotEqual, col("kind"), lit(excluded))),
            })
        }
    };

    let text_pred = match rng.pick(9) {
        0 => return kind_expr,
        1 => cmp(
            Comparator::Equal,
            col("text"),
            lit(SPELLINGS[rng.pick(SPELLINGS.len())]),
        ),
        2 => cmp(
            Comparator::NotEqual,
            col("text"),
            lit(SPELLINGS[rng.pick(SPELLINGS.len())]),
        ),
        3 => PlanExpression::In(ExpressionPair {
            left: Box::new(col("text")),
            right: Box::new(PlanExpression::List(vec![
                lit(SPELLINGS[rng.pick(SPELLINGS.len())]),
                lit(SPELLINGS[rng.pick(SPELLINGS.len())]),
            ])),
        }),
        4 => PlanExpression::NotIn(ExpressionPair {
            left: Box::new(col("text")),
            right: Box::new(PlanExpression::List(vec![
                lit(SPELLINGS[rng.pick(SPELLINGS.len())]),
                lit(SPELLINGS[rng.pick(SPELLINGS.len())]),
            ])),
        }),
        5 => call_fn(Function::StartsWith, vec![col("text"), lit("foo_")]),
        6 => call_fn(Function::EndsWith, vec![col("text"), lit("_end")]),
        7 => call_fn(
            Function::Matches,
            vec![col("text"), lit("^(eval|MARKER|decoded)")],
        ),
        _ => call_fn(
            Function::GlobAny,
            vec![
                col("text"),
                PlanExpression::List(vec![lit("*eval*"), lit("foo_*")]),
            ],
        ),
    };
    let wrapped = if rng.pick(4) == 0 {
        PlanExpression::Not(Box::new(text_pred))
    } else {
        text_pred
    };
    PlanExpression::And(ExpressionPair {
        left: Box::new(kind_expr),
        right: Box::new(wrapped),
    })
}

/// Extract normalized string rows resolving `Symbol` columns via `dict`.
fn extract_decoded_rows(
    table_val: NodeTable<TestTable>,
    shape: &Shape,
    dict: &Dictionary,
) -> Vec<Vec<String>> {
    let NodeTable::Materialized(tbl) = table_val else {
        return Vec::new();
    };
    let cols = ryo_table::table::service::columns(shape);
    tbl.rows_as_words()
        .into_iter()
        .map(|row| {
            row.into_iter()
                .zip(cols)
                .map(|(word, field)| match field.kind {
                    CellKind::Symbol if word != u64::MAX => {
                        let id = u32::try_from(word).unwrap();
                        let bytes: &[u8] = TextBytes::from(&dict[id.into()]).into();
                        format!("S:{}", String::from_utf8_lossy(bytes))
                    }
                    CellKind::Symbol
                    | CellKind::Node
                    | CellKind::File
                    | CellKind::Span
                    | CellKind::Number
                    | CellKind::Flag => format!("{word}"),
                })
                .collect()
        })
        .collect()
}

/// Execute `run.root` with prefix ON vs OFF and assert bit-for-bit identical rows or faults.
fn assert_prefix_parity(run: &ParityRun<'_>) -> Result<Vec<Vec<String>>, OperatorFault> {
    let runner = RunService::new(
        builder::kernels(ryo_symbols::factory::new(Off), Off),
        StopsService::new(crate::FunctionItems::all(), Off),
        Off,
    );
    let shape = preparing::shape(run.program, run.root);
    let filled_vec = match run.antijoin_table {
        Some(tbl) => vec![TestTable::from_rows(&elements_shape(), &[]), tbl.clone()],
        None => vec![TestTable::from_rows(&elements_shape(), &[])],
    };

    let mut buf_on = crate::FileBuffers::from(Store::<false>::default());
    let mut res_on = SynthResources {
        dictionaries: ryo_symbols::factory::new(Off),
        source: run.source.to_vec(),
        symbols: ryo_symbols::factory::new(Off).layer(run.base_dict),
    };
    let mut in_on = SynthInputs {
        tree: run.tree,
        file: CellWord::from(7_u64),
        kind_words: run.kind_words,
        text_kinds: run.text_kinds,
        extent: run.extent,
        filled: filled_vec.clone(),
    };
    begin_active_selection(&mut buf_on);
    activate_root(&mut buf_on, run.program, run.root);
    PrefixService::new(Off).execute_active_pass(
        run.program,
        &PrefixPassInput {
            tree: run.tree,
            source: OpenFileBytes::from(run.source),
            kind_words: run.kind_words,
            field_words: &[],
            text_kinds: run.text_kinds,
        },
        |rel| {
            if u32::from(rel) == 0 {
                run.extent
            } else {
                NativeExtent::Filled
            }
        },
        &mut buf_on,
    );
    let out_on = runner
        .run(run.program, run.root, &mut buf_on, &mut in_on, &mut res_on)
        .map(|()| extract_decoded_rows(table(&buf_on, run.root), shape, &res_on.symbols));

    let mut buf_off = crate::FileBuffers::from(Store::<false>::default());
    let mut res_off = SynthResources {
        dictionaries: ryo_symbols::factory::new(Off),
        source: run.source.to_vec(),
        symbols: ryo_symbols::factory::new(Off).layer(run.base_dict),
    };
    let mut in_off = SynthInputs {
        tree: run.tree,
        file: CellWord::from(7_u64),
        kind_words: run.kind_words,
        text_kinds: run.text_kinds,
        extent: run.extent,
        filled: filled_vec,
    };
    let out_off = runner
        .run(
            run.program,
            run.root,
            &mut buf_off,
            &mut in_off,
            &mut res_off,
        )
        .map(|()| extract_decoded_rows(table(&buf_off, run.root), shape, &res_off.symbols));

    assert_eq!(
        out_on, out_off,
        "prefix ON vs OFF diverged for root {:?}",
        run.root
    );
    out_on
}

/// Build one projected `SelectItem` list for case `case_idx`.
fn select_projection_items(case_idx: usize, use_no_text_base: bool) -> Vec<SelectItem> {
    match case_idx % 4 {
        0 => vec![
            SelectItem {
                name: ColumnName::from("id".to_owned()),
                value: col("id"),
            },
            SelectItem {
                name: ColumnName::from("span".to_owned()),
                value: col("span"),
            },
        ],
        1 if !use_no_text_base => vec![
            SelectItem {
                name: ColumnName::from("id".to_owned()),
                value: col("id"),
            },
            SelectItem {
                name: ColumnName::from("text".to_owned()),
                value: col("text"),
            },
            SelectItem {
                name: ColumnName::from("span".to_owned()),
                value: col("span"),
            },
        ],
        2 if !use_no_text_base => vec![
            SelectItem {
                name: ColumnName::from("text".to_owned()),
                value: col("text"),
            },
            SelectItem {
                name: ColumnName::from("kind".to_owned()),
                value: col("kind"),
            },
        ],
        _ => vec![
            SelectItem {
                name: ColumnName::from("id".to_owned()),
                value: col("id"),
            },
            SelectItem {
                name: ColumnName::from("kind".to_owned()),
                value: col("kind"),
            },
            SelectItem {
                name: ColumnName::from("file".to_owned()),
                value: col("file"),
            },
            SelectItem {
                name: ColumnName::from("span".to_owned()),
                value: col("span"),
            },
        ],
    }
}

/// Build the `SourceMatches` call exercising existential span regex filtering.
fn make_source_matches_call() -> OperatorCall {
    OperatorCall::SourceMatches(SourceMatchesArguments {
        from: 1.into(),
        span: ColumnName::from("span".to_owned()),
        base_line: OptionalColumn::Unwritten,
        pattern: "(MARKER|eval|foo)".to_owned().into(),
        output: ColumnName::from("mspan".to_owned()),
        line_output: OptionalColumn::Unwritten,
        capture: OptionalColumn::Unwritten,
        capture_output: OptionalColumn::Unwritten,
        capture_text_output: OptionalColumn::Unwritten,
        capture_line_output: OptionalColumn::Unwritten,
        capture_texts: Vec::new(),
    })
}

/// Tail calls and borrowed inputs used by [`attach_differential_tail`].
struct TailPlan<'a> {
    /// `[source_matches, proj_after_sm, proj_dedup, antijoin]` operator calls.
    calls: &'a [OperatorCall; 4],
    /// Single-node input `[Node(select_id)]`.
    unary_inputs: &'a [PlanInput<'a>; 1],
    /// Two-node input `[Node(select_id), Relation(1)]`.
    anti_inputs: &'a [PlanInput<'a>; 2],
    /// Schema for the supplementary antijoin table.
    supp_shape: &'a Shape,
}

/// Attach optional `SourceMatches`, deduplicating `Project`, or `Antijoin` tail to `select_id`.
fn attach_differential_tail<'a>(
    logical: &mut crate::prepare::types::LogicalProgram<'a>,
    case_idx: usize,
    select_id: PlanNodeId,
    tail: &TailPlan<'a>,
    coverage: &mut OracleCoverage,
) -> (PlanNodeId, Option<TestTable>) {
    if case_idx % 4 != 2 && case_idx.is_multiple_of(6) {
        let sm_id = preparing::node(
            logical,
            LogicalNode {
                call: &tail.calls[0],
                inputs: PlanInputList(tail.unary_inputs),
                scope: StepScope::PerFile,
            },
        );
        coverage.source_matches += 1;
        return (sm_id, None);
    }
    if case_idx % 4 == 2 {
        coverage.dedup_project += 1;
        let proj = preparing::node(
            logical,
            LogicalNode {
                call: &tail.calls[2],
                inputs: PlanInputList(tail.unary_inputs),
                scope: StepScope::PerFile,
            },
        );
        return (proj, None);
    }
    if case_idx % 4 != 2 && case_idx.is_multiple_of(5) {
        let anti = preparing::node(
            logical,
            LogicalNode {
                call: &tail.calls[3],
                inputs: PlanInputList(tail.anti_inputs),
                scope: StepScope::PerFile,
            },
        );
        return (
            anti,
            Some(TestTable::from_rows(tail.supp_shape, &[&[1], &[3]])),
        );
    }
    (select_id, None)
}

/// Build the 4 optional tail operator calls used by [`prepare_differential_case`].
fn make_tail_calls() -> [OperatorCall; 4] {
    [
        make_source_matches_call(),
        OperatorCall::Project(ProjectArguments {
            from: 2.into(),
            columns: vec![ColumnName::from("id".to_owned())],
        }),
        OperatorCall::Project(ProjectArguments {
            from: 1.into(),
            columns: vec![ColumnName::from("kind".to_owned())],
        }),
        OperatorCall::Antijoin(AntijoinArguments {
            left: 1.into(),
            right: 2.into(),
            left_on: vec![ColumnName::from("id".to_owned())],
            right_on: vec![ColumnName::from("id".to_owned())],
        }),
    ]
}

/// Build the `Select` operator call for one randomized differential case.
fn make_case_select_call(case_idx: usize, use_no_text_base: bool, rng: &mut Rng) -> OperatorCall {
    let cond = if use_no_text_base {
        cmp(
            Comparator::Equal,
            col("kind"),
            lit(KINDS[1 + rng.pick(KINDS.len() - 1)]),
        )
    } else {
        random_condition(rng, &KINDS[1..])
    };
    OperatorCall::Select(SelectArguments {
        sources: vec![SelectSource {
            step: 0.into(),
            alias: SourceAlias::Unwritten,
        }],
        columns: SelectedColumns::Items(select_projection_items(case_idx, use_no_text_base).into()),
        condition: RowCondition::Tested(cond.into()),
        probe: ProbeMark::Unmarked,
        count: CountMark::Unmarked,
    })
}

/// Build the synthetic per-case logical plan (`Base -> Select -> optional tail`), returning
/// `(prepared_program, root_id, frozen_dict, optional_antijoin_table)`.
fn prepare_differential_case(
    case_idx: usize,
    rng: &mut Rng,
    frozen: &FrozenDictionary,
    kind_words: &[CellWord],
    prep: &PrepareService<
        crate::KernelsService<
            crate::CompareService<Off>,
            Off,
            impl ryo_symbols::intern::interface::InternServicePort,
        >,
        Off,
        impl ryo_symbols::intern::interface::InternServicePort,
    >,
    coverage: &mut OracleCoverage,
) -> (
    PreparedProgram,
    PlanNodeId,
    FrozenDictionary,
    Option<TestTable>,
) {
    let cols_full = [0_u32, 1, 2, 3, 4].map(ColumnNumber::from);
    let cols_no_text = [0_u32, 1, 3, 4].map(ColumnNumber::from);
    let supp_shape = Shape::from(vec![ShapeColumn {
        name: ColumnName::from("id".to_owned()),
        kind: CellKind::Node,
    }]);
    let use_no_text_base = case_idx.is_multiple_of(7);
    let tree_input = PlanInput::Tree(TreeInput {
        relation: 0.into(),
        catalog: Relation::SyntaxTree,
        slot: Count::from(0_usize),
        form: TreeForm::Elements,
        columns: if use_no_text_base {
            &cols_no_text
        } else {
            &cols_full
        },
    });
    let mut logical = preparing::logical_program();
    preparing::input(
        &mut logical,
        tree_input,
        if use_no_text_base {
            elements_no_text_shape()
        } else {
            elements_shape()
        },
    );
    preparing::input(
        &mut logical,
        PlanInput::Relation(1.into()),
        supp_shape.clone(),
    );

    let base_call = OperatorCall::Base(0.into());
    let base_inputs = [tree_input];
    let base_id = preparing::node(
        &mut logical,
        LogicalNode {
            call: &base_call,
            inputs: PlanInputList(&base_inputs),
            scope: StepScope::PerFile,
        },
    );
    let select_call = make_case_select_call(case_idx, use_no_text_base, rng);
    let select_inputs = [PlanInput::Node(base_id)];
    let select_id = preparing::node(
        &mut logical,
        LogicalNode {
            call: &select_call,
            inputs: PlanInputList(&select_inputs),
            scope: StepScope::PerFile,
        },
    );

    let tail_calls = make_tail_calls();
    let tail_unary = [PlanInput::Node(select_id)];
    let tail_anti = [PlanInput::Node(select_id), PlanInput::Relation(1.into())];
    let tail_plan = TailPlan {
        calls: &tail_calls,
        unary_inputs: &tail_unary,
        anti_inputs: &tail_anti,
        supp_shape: &supp_shape,
    };
    let (tail_id, antijoin_table) =
        attach_differential_tail(&mut logical, case_idx, select_id, &tail_plan, coverage);
    let proj_sm_inputs = [PlanInput::Node(tail_id)];
    let root_id = if case_idx % 4 != 2 && case_idx.is_multiple_of(12) {
        preparing::node(
            &mut logical,
            LogicalNode {
                call: &tail_calls[1],
                inputs: PlanInputList(&proj_sm_inputs),
                scope: StepScope::PerFile,
            },
        )
    } else {
        tail_id
    };
    preparing::emit(&mut logical, 0.into(), root_id, ColumnNumber::from(0_u32));

    let mut prep_dict = ryo_symbols::factory::new(Off).layer(frozen);
    let prep_kinds = if case_idx.is_multiple_of(2) {
        &[][..]
    } else {
        kind_words
    };
    let program = prep
        .prepare(&logical, prep_kinds, &mut prep_dict)
        .expect("prepare synthetic prefix plan");
    let prep_frozen = ryo_symbols::intern::interface::InternServicePort::freeze(
        &ryo_symbols::factory::new(Off),
        prep_dict,
    );
    (program, root_id, prep_frozen, antijoin_table)
}

/// Execute one randomized differential case and accumulate `coverage`.
fn run_differential_case(
    case_idx: usize,
    rng: &mut Rng,
    frozen: &FrozenDictionary,
    kind_words: &[CellWord],
    prep: &PrepareService<
        crate::KernelsService<
            crate::CompareService<Off>,
            Off,
            impl ryo_symbols::intern::interface::InternServicePort,
        >,
        Off,
        impl ryo_symbols::intern::interface::InternServicePort,
    >,
    coverage: &mut OracleCoverage,
) {
    let with_embedded = case_idx.is_multiple_of(3);
    let inject_bad_span = case_idx % 17 == 1;
    let inject_no_span = case_idx % 13 == 2;
    let (tree, source) = build_synthetic_tree(rng, with_embedded, inject_bad_span, inject_no_span);
    assert_eq!(
        ryo_tree::tree_read::service::has_embedded_segments(&tree),
        if with_embedded {
            Presence::Present
        } else {
            Presence::Absent
        }
    );
    let extent = match case_idx % 5 {
        0 | 2 => NativeExtent::Own,
        1 | 3 => NativeExtent::Whole,
        _ => NativeExtent::Filled,
    };
    if with_embedded && matches!(extent, NativeExtent::Own) {
        coverage.embedded_own += 1;
    }
    if with_embedded && matches!(extent, NativeExtent::Whole) {
        coverage.embedded_whole += 1;
    }
    let text_kinds = [
        TextCarriage::Omitted,
        TextCarriage::Carries,
        if case_idx.is_multiple_of(2) {
            TextCarriage::Omitted
        } else {
            TextCarriage::Carries
        },
        TextCarriage::Carries,
        TextCarriage::Carries,
        TextCarriage::Carries,
    ];
    let (program, root_id, prep_frozen, antijoin_table) =
        prepare_differential_case(case_idx, rng, frozen, kind_words, prep, coverage);
    if has_matchers(&program) == Presence::Present {
        coverage.compiled += 1;
        assert!(usize::from(compiled_matcher_count(&program)) >= 1);
        assert!(usize::from(compiled_node_count(&program)) >= 1);
    }
    match assert_prefix_parity(&ParityRun {
        program: &program,
        root: root_id,
        tree: &tree,
        source: &source,
        base_dict: &prep_frozen,
        kind_words,
        text_kinds: &text_kinds,
        extent,
        antijoin_table: antijoin_table.as_ref(),
    }) {
        Ok(out_rows) if out_rows.is_empty() => coverage.empty += 1,
        Ok(_) => coverage.non_empty += 1,
        Err(_) => coverage.faults += 1,
    }
}

#[test]
fn shield_a_prefix_differential_oracle_300_plans() {
    let fixture_words = ryo_symbols::factory::new(Off);
    let mut rng = Rng(SEED);
    let mut dict = ryo_symbols::factory::new(Off).layer(&FrozenDictionary::default());
    let kind_vocab = intern_kind_words(&mut dict);
    let kind_words = kind_vocab.vocabulary_words();
    for &sp in SPELLINGS {
        let _id = fixture_words.intern(&mut dict, sp.as_bytes().into());
    }
    let frozen = ryo_symbols::intern::interface::InternServicePort::freeze(
        &ryo_symbols::factory::new(Off),
        dict,
    );
    let prep = PrepareService::new(
        builder::kernels(ryo_symbols::factory::new(Off), Off),
        ryo_symbols::factory::new(Off),
        Off,
    );
    let mut coverage = OracleCoverage::default();
    for case_idx in 0_usize..300_usize {
        run_differential_case(
            case_idx,
            &mut rng,
            &frozen,
            kind_words,
            &prep,
            &mut coverage,
        );
    }
    assert!(
        coverage.compiled >= 280,
        "expected >=280 compiled plans, got {}",
        coverage.compiled
    );
    assert!(coverage.non_empty >= 40);
    assert!(coverage.empty >= 40);
    assert!(coverage.faults >= 5);
    assert!(coverage.embedded_own >= 15);
    assert!(coverage.embedded_whole >= 15);
    assert!(coverage.source_matches >= 20);
    assert!(coverage.dedup_project >= 50);
}

/// Helper building a 2-column `(id, text)` select over `base_id`.
fn make_id_text_select(cond: PlanExpression) -> OperatorCall {
    OperatorCall::Select(SelectArguments {
        sources: vec![SelectSource {
            step: 0.into(),
            alias: SourceAlias::Unwritten,
        }],
        columns: SelectedColumns::Items(
            vec![
                SelectItem {
                    name: ColumnName::from("id".to_owned()),
                    value: col("id"),
                },
                SelectItem {
                    name: ColumnName::from("text".to_owned()),
                    value: col("text"),
                },
            ]
            .into(),
        ),
        condition: RowCondition::Tested(cond.into()),
        probe: ProbeMark::Unmarked,
        count: CountMark::Unmarked,
    })
}

/// Build the hand-crafted tree exercising `Omitted`, `Decoded`, `AsWritten`, and embedded `Own`/`Whole`.
fn build_direct_reference_tree(source: &[u8]) -> FileTree<Off> {
    let mut tree = FileTreeFactory::new(Off).empty();
    let mut sink = ryo_tree::tree_write::service::writer(&mut tree, Count::from(16_usize));
    sink.enter_node(0_u16.into(), 0_u16.into(), Offset::from(0));
    sink.token(1_u16.into(), 0_u16.into(), Offset::from(0), Offset::from(8));
    sink.token(2_u16.into(), 0_u16.into(), Offset::from(0), Offset::from(8));
    sink.decoded_token(
        3_u16.into(),
        0_u16.into(),
        Offset::from(0),
        Offset::from(8),
        "decoded_secret".into(),
    );
    sink.token(
        4_u16.into(),
        0_u16.into(),
        Offset::from(9),
        Offset::from(17),
    );
    sink.leave_node(Offset::from(17));
    let embedded_str = std::str::from_utf8(source).unwrap_or("");
    let _emb = sink.embed(
        0_u32.into(),
        EmbeddedText {
            text: embedded_str.into(),
            mapping: EmbeddedMapping::Exact(Offset::from(0)),
        },
    );
    sink.enter_node(0_u16.into(), 0_u16.into(), Offset::from(0));
    sink.decoded_token(
        3_u16.into(),
        0_u16.into(),
        Offset::from(0),
        Offset::from(8),
        "decoded_secret".into(),
    );
    sink.leave_node(Offset::from(17));
    let _done = ryo_tree::tree_write::service::finished(&mut sink);
    tree
}

/// Prepare the three-node `(omitted_hit, omitted_miss, decoded)` program for direct reference testing.
fn prepare_direct_reference_program(dict: &mut Dictionary) -> (PreparedProgram, [PlanNodeId; 3]) {
    let cols = [0_u32, 1, 2, 3, 4].map(ColumnNumber::from);
    let tree_in = PlanInput::Tree(TreeInput {
        relation: 0.into(),
        catalog: Relation::SyntaxTree,
        slot: Count::from(0_usize),
        form: TreeForm::Elements,
        columns: &cols,
    });
    let mut logical = preparing::logical_program();
    preparing::input(&mut logical, tree_in, elements_shape());
    let base_call = OperatorCall::Base(0.into());
    let root_inputs = [tree_in];
    let base_id = preparing::node(
        &mut logical,
        LogicalNode {
            call: &base_call,
            inputs: PlanInputList(&root_inputs),
            scope: StepScope::PerFile,
        },
    );
    let sel_in = [PlanInput::Node(base_id)];
    let calls = [
        make_id_text_select(PlanExpression::And(ExpressionPair {
            left: Box::new(cmp(Comparator::Equal, col("kind"), lit("invoke"))),
            right: Box::new(cmp(Comparator::Equal, col("text"), lit(""))),
        })),
        make_id_text_select(PlanExpression::And(ExpressionPair {
            left: Box::new(cmp(Comparator::Equal, col("kind"), lit("invoke"))),
            right: Box::new(cmp(Comparator::Equal, col("text"), lit("raw_text"))),
        })),
        make_id_text_select(PlanExpression::And(ExpressionPair {
            left: Box::new(cmp(Comparator::Equal, col("kind"), lit("literal"))),
            right: Box::new(cmp(Comparator::Equal, col("text"), lit("decoded_secret"))),
        })),
    ];
    let nodes = [0_u32, 1, 2].map(|idx| {
        let node = preparing::node(
            &mut logical,
            LogicalNode {
                call: &calls[usize::try_from(idx).unwrap()],
                inputs: PlanInputList(&sel_in),
                scope: StepScope::PerFile,
            },
        );
        preparing::emit(&mut logical, idx.into(), node, 0.into());
        node
    });
    let program = PrepareService::new(
        builder::kernels(ryo_symbols::factory::new(Off), Off),
        ryo_symbols::factory::new(Off),
        Off,
    )
    .prepare(&logical, &[], dict)
    .expect("prepare");
    (program, nodes)
}

#[test]
fn prefix_direct_reference_oracle_decoded_omitted_embedded_and_faults() {
    let source = b"raw_text MARK_hit".to_vec();
    let mut dict = ryo_symbols::factory::new(Off).layer(&FrozenDictionary::default());
    let kind_vocab = intern_kind_words(&mut dict);
    let kind_words = kind_vocab.vocabulary_words();
    let tree = build_direct_reference_tree(&source);
    assert_eq!(
        ryo_tree::tree_read::service::has_embedded_segments(&tree),
        Presence::Present
    );
    let text_kinds = [
        TextCarriage::Omitted,
        TextCarriage::Carries,
        TextCarriage::Omitted,
        TextCarriage::Carries,
        TextCarriage::Carries,
        TextCarriage::Carries,
    ];
    let (program, [node_omitted_hit, node_omitted_miss, node_decoded]) =
        prepare_direct_reference_program(&mut dict);
    let frozen = ryo_symbols::intern::interface::InternServicePort::freeze(
        &ryo_symbols::factory::new(Off),
        dict,
    );
    let run_query = |root, extent| {
        assert_prefix_parity(&ParityRun {
            program: &program,
            root,
            tree: &tree,
            source: &source,
            base_dict: &frozen,
            kind_words,
            text_kinds: &text_kinds,
            extent,
            antijoin_table: None,
        })
        .expect("query ok")
    };
    assert_eq!(
        run_query(node_omitted_hit, NativeExtent::Own),
        vec![vec!["2".to_owned(), "S:".to_owned()]]
    );
    assert_eq!(
        run_query(node_omitted_miss, NativeExtent::Own),
        Vec::<Vec<String>>::new()
    );
    let own_decoded = run_query(node_decoded, NativeExtent::Own);
    assert_eq!(own_decoded.len(), 1_usize);
    assert_eq!(own_decoded[0][1], "S:decoded_secret");
    let whole_decoded = run_query(node_decoded, NativeExtent::Whole);
    assert_eq!(whole_decoded.len(), 2_usize);
    assert_eq!(whole_decoded[0][1], "S:decoded_secret");
    assert_eq!(whole_decoded[1][1], "S:decoded_secret");
}

/// Helper building a 1-column `(id)` select matching one `(kind, text)` pair.
fn make_id_pair_select(kind_name: &str, text_val: &str) -> OperatorCall {
    OperatorCall::Select(SelectArguments {
        sources: vec![SelectSource {
            step: 0.into(),
            alias: SourceAlias::Unwritten,
        }],
        columns: SelectedColumns::Items(
            vec![SelectItem {
                name: ColumnName::from("id".to_owned()),
                value: col("id"),
            }]
            .into(),
        ),
        condition: RowCondition::Tested(
            PlanExpression::And(ExpressionPair {
                left: Box::new(cmp(Comparator::Equal, col("kind"), lit(kind_name))),
                right: Box::new(cmp(Comparator::Equal, col("text"), lit(text_val))),
            })
            .into(),
        ),
        probe: ProbeMark::Unmarked,
        count: CountMark::Unmarked,
    })
}

/// Prepare the 2-node program used to test frame coloring, restricted frame, and shrink caps.
fn prepare_coloring_test_program(
    kind_words: &[CellWord],
    dict: &mut Dictionary,
) -> (PreparedProgram, PlanNodeId, PlanNodeId) {
    let cols = [0_u32, 1, 2, 3, 4].map(ColumnNumber::from);
    let tree_in = PlanInput::Tree(TreeInput {
        relation: 0.into(),
        catalog: Relation::SyntaxTree,
        slot: Count::from(0_usize),
        form: TreeForm::Elements,
        columns: &cols,
    });
    let mut logical = preparing::logical_program();
    preparing::input(&mut logical, tree_in, elements_shape());
    let base_call = OperatorCall::Base(0.into());
    let root_inputs = [tree_in];
    let base_id = preparing::node(
        &mut logical,
        LogicalNode {
            call: &base_call,
            inputs: PlanInputList(&root_inputs),
            scope: StepScope::PerFile,
        },
    );
    let sel_in = [PlanInput::Node(base_id)];
    let first_call = make_id_pair_select("ident", "eval");
    let second_call = make_id_pair_select("invoke", "exec");
    let first_node = preparing::node(
        &mut logical,
        LogicalNode {
            call: &first_call,
            inputs: PlanInputList(&sel_in),
            scope: StepScope::PerFile,
        },
    );
    let second_node = preparing::node(
        &mut logical,
        LogicalNode {
            call: &second_call,
            inputs: PlanInputList(&sel_in),
            scope: StepScope::PerFile,
        },
    );
    preparing::emit(&mut logical, 0.into(), first_node, 0.into());
    preparing::emit(&mut logical, 1.into(), second_node, 0.into());
    let program = PrepareService::new(
        builder::kernels(ryo_symbols::factory::new(Off), Off),
        ryo_symbols::factory::new(Off),
        Off,
    )
    .prepare(&logical, kind_words, dict)
    .expect("prepare");
    (program, first_node, second_node)
}

#[test]
fn prefix_respects_frame_coloring_restricted_frame_and_shrink_caps() {
    let mut dict = ryo_symbols::factory::new(Off).layer(&FrozenDictionary::default());
    let kind_vocab = intern_kind_words(&mut dict);
    let kind_words = kind_vocab.vocabulary_words();
    let text_kinds = [TextCarriage::Carries; 6];
    let source = b"eval exec".to_vec();
    let mut tree = FileTreeFactory::new(Off).empty();
    let mut sink = ryo_tree::tree_write::service::writer(&mut tree, Count::from(6_000_usize));
    sink.enter_node(0_u16.into(), 0_u16.into(), Offset::from(0));
    for _ in 0_usize..5_000_usize {
        sink.token(1_u16.into(), 0_u16.into(), Offset::from(0), Offset::from(4));
    }
    sink.token(2_u16.into(), 0_u16.into(), Offset::from(5), Offset::from(9));
    sink.leave_node(Offset::from(9));
    let _done = ryo_tree::tree_write::service::finished(&mut sink);

    let (program, first_node, second_node) = prepare_coloring_test_program(kind_words, &mut dict);
    let frozen = ryo_symbols::intern::interface::InternServicePort::freeze(
        &ryo_symbols::factory::new(Off),
        dict,
    );
    let runner = RunService::new(
        builder::kernels(ryo_symbols::factory::new(Off), Off),
        StopsService::new(crate::FunctionItems::all(), Off),
        Off,
    );
    let mut buffers = crate::FileBuffers::from(Store::<false>::default());

    set_coloring(
        &mut buffers,
        FrameColoring::Colored(Arc::new(SlotColoring {
            fingerprint: ColoringFingerprint(99_u64),
            node_to_slot: Box::from([FrameSlot(1), FrameSlot(0), FrameSlot(0)]),
            slot_count: Count::from(2_usize),
        })),
    );
    PrefixService::new(Off).run_prefix_pass(
        &program,
        &[first_node, second_node],
        &PrefixPassInput {
            tree: &tree,
            source: OpenFileBytes::from(source.as_slice()),
            kind_words,
            field_words: &[],
            text_kinds: &text_kinds,
        },
        |_| NativeExtent::Own,
        &mut buffers,
    );
    assert!(matches!(rows(&buffers, first_node), NodeRows::Absent));
    assert!(matches!(rows(&buffers, second_node), NodeRows::Absent));
    assert!(
        buffers
            .as_ref()
            .prefix_ref()
            .expect("prefix")
            .hit_positions
            .len()
            > SOFT_CAP_PREFIX_HITS
    );

    let mut res = SynthResources {
        dictionaries: ryo_symbols::factory::new(Off),
        source: source.clone(),
        symbols: ryo_symbols::factory::new(Off).layer(&frozen),
    };
    let mut inputs = SynthInputs {
        tree: &tree,
        file: CellWord::from(1_u64),
        kind_words,
        text_kinds: &text_kinds,
        extent: NativeExtent::Own,
        filled: Vec::new(),
    };
    with_restricted_frame(&mut buffers, |buf| {
        assert_eq!(
            buf.as_ref().prefix_ref().expect("prefix").suspended_depth.0,
            1
        );
    });
    assert_eq!(
        buffers
            .as_ref()
            .prefix_ref()
            .expect("prefix")
            .suspended_depth
            .0,
        0
    );

    runner
        .run(&program, first_node, &mut buffers, &mut inputs, &mut res)
        .expect("run first_node");
    let NodeTable::Materialized(tbl_first) = table(&buffers, first_node) else {
        panic!("expected 5000 hits for first_node");
    };
    assert_eq!(tbl_first.rows_as_words().len(), 5_000_usize);
    release_frame_nodes(&mut buffers, &[first_node]);

    runner
        .run(&program, second_node, &mut buffers, &mut inputs, &mut res)
        .expect("run second_node");
    let NodeTable::Materialized(tbl_second) = table(&buffers, second_node) else {
        panic!("expected 1 hit for second_node");
    };
    assert_eq!(tbl_second.rows_as_words().len(), 1_usize);

    ended(&mut buffers);
    let after = buffers.as_ref().prefix_ref().expect("prefix");
    assert!(after.hit_positions.capacity() <= SOFT_CAP_PREFIX_HITS);
}

#[test]
fn prefix_preserves_all_hits_across_three_aliased_kind_codes() {
    let fixture_words = ryo_symbols::factory::new(Off);
    let mut dict = ryo_symbols::factory::new(Off).layer(&FrozenDictionary::default());
    let root_word = CellWord::from(u64::from(u32::from(
        fixture_words.intern(&mut dict, b"root".as_slice().into()),
    )));
    let shared_word = CellWord::from(u64::from(u32::from(
        fixture_words.intern(&mut dict, b"ident".as_slice().into()),
    )));
    let kind_vocab = TestTable::vocabulary([root_word, shared_word, shared_word, shared_word]);
    let kind_words = kind_vocab.vocabulary_words();
    let text_kinds = [
        TextCarriage::Omitted,
        TextCarriage::Carries,
        TextCarriage::Carries,
        TextCarriage::Carries,
    ];
    let source = b"eval".to_vec();
    let mut tree = FileTreeFactory::new(Off).empty();
    let mut sink = ryo_tree::tree_write::service::writer(&mut tree, Count::from(8_usize));
    sink.enter_node(0_u16.into(), 0_u16.into(), Offset::from(0));
    sink.token(1_u16.into(), 0_u16.into(), Offset::from(0), Offset::from(4));
    sink.token(2_u16.into(), 0_u16.into(), Offset::from(0), Offset::from(4));
    sink.token(3_u16.into(), 0_u16.into(), Offset::from(0), Offset::from(4));
    sink.leave_node(Offset::from(4));
    let _done = ryo_tree::tree_write::service::finished(&mut sink);

    let cols = [0_u32, 1, 2, 3, 4].map(ColumnNumber::from);
    let tree_in = PlanInput::Tree(TreeInput {
        relation: 0.into(),
        catalog: Relation::SyntaxTree,
        slot: Count::from(0_usize),
        form: TreeForm::Elements,
        columns: &cols,
    });
    let mut logical = preparing::logical_program();
    preparing::input(&mut logical, tree_in, elements_shape());
    let base_call = OperatorCall::Base(0.into());
    let root_inputs = [tree_in];
    let base_id = preparing::node(
        &mut logical,
        LogicalNode {
            call: &base_call,
            inputs: PlanInputList(&root_inputs),
            scope: StepScope::PerFile,
        },
    );
    let sel_inputs = [PlanInput::Node(base_id)];
    let sel_call = make_id_pair_select("ident", "eval");
    let sel_id = preparing::node(
        &mut logical,
        LogicalNode {
            call: &sel_call,
            inputs: PlanInputList(&sel_inputs),
            scope: StepScope::PerFile,
        },
    );
    preparing::emit(&mut logical, 0.into(), sel_id, 0.into());
    let program = PrepareService::new(
        builder::kernels(ryo_symbols::factory::new(Off), Off),
        ryo_symbols::factory::new(Off),
        Off,
    )
    .prepare(&logical, kind_words, &mut dict)
    .expect("prepare");
    let frozen = ryo_symbols::intern::interface::InternServicePort::freeze(
        &ryo_symbols::factory::new(Off),
        dict,
    );
    let rows_out = assert_prefix_parity(&ParityRun {
        program: &program,
        root: sel_id,
        tree: &tree,
        source: &source,
        base_dict: &frozen,
        kind_words,
        text_kinds: &text_kinds,
        extent: NativeExtent::Own,
        antijoin_table: None,
    })
    .expect("aliased kinds ok");
    assert_eq!(
        rows_out,
        vec![
            vec!["1".to_owned()],
            vec!["2".to_owned()],
            vec!["3".to_owned()],
        ]
    );
}

/// Build a tiny tree whose `ident` token has a valid span (`0..4`) and `invoke` has an out-of-bounds span (`0..99`).
fn build_invalid_invoke_span_tree() -> (FileTree<Off>, Vec<u8>) {
    let source = b"eval".to_vec();
    let mut tree = FileTreeFactory::new(Off).empty();
    let mut sink = ryo_tree::tree_write::service::writer(&mut tree, Count::from(4_usize));
    sink.enter_node(0_u16.into(), 0_u16.into(), Offset::from(0));
    sink.token(1_u16.into(), 0_u16.into(), Offset::from(0), Offset::from(4));
    sink.token(
        2_u16.into(),
        0_u16.into(),
        Offset::from(0),
        Offset::from(99),
    );
    sink.leave_node(Offset::from(4));
    let _done = ryo_tree::tree_write::service::finished(&mut sink);
    (tree, source)
}

#[test]
fn prefix_chained_select_narrowing_preserves_invalid_span_fault() {
    let mut dict = ryo_symbols::factory::new(Off).layer(&FrozenDictionary::default());
    let kind_vocab = intern_kind_words(&mut dict);
    let kind_words = kind_vocab.vocabulary_words();
    let text_kinds = [TextCarriage::Carries; 6];
    let (tree, source) = build_invalid_invoke_span_tree();

    let cols = [0_u32, 1, 2, 3, 4].map(ColumnNumber::from);
    let tree_in = PlanInput::Tree(TreeInput {
        relation: 0.into(),
        catalog: Relation::SyntaxTree,
        slot: Count::from(0_usize),
        form: TreeForm::Elements,
        columns: &cols,
    });
    let mut logical = preparing::logical_program();
    preparing::input(&mut logical, tree_in, elements_shape());
    let base_call = OperatorCall::Base(0.into());
    let root_inputs = [tree_in];
    let base_id = preparing::node(
        &mut logical,
        LogicalNode {
            call: &base_call,
            inputs: PlanInputList(&root_inputs),
            scope: StepScope::PerFile,
        },
    );
    let first_call = OperatorCall::Select(SelectArguments {
        sources: vec![SelectSource {
            step: 0.into(),
            alias: SourceAlias::Unwritten,
        }],
        columns: SelectedColumns::All,
        condition: RowCondition::Tested(
            PlanExpression::Or(ExpressionPair {
                left: Box::new(cmp(Comparator::Equal, col("kind"), lit("ident"))),
                right: Box::new(cmp(Comparator::Equal, col("kind"), lit("invoke"))),
            })
            .into(),
        ),
        probe: ProbeMark::Unmarked,
        count: CountMark::Unmarked,
    });
    let first_inputs = [PlanInput::Node(base_id)];
    let first_id = preparing::node(
        &mut logical,
        LogicalNode {
            call: &first_call,
            inputs: PlanInputList(&first_inputs),
            scope: StepScope::PerFile,
        },
    );
    let second_call = make_id_text_select(cmp(Comparator::Equal, col("kind"), lit("ident")));
    let second_inputs = [PlanInput::Node(first_id)];
    let second_id = preparing::node(
        &mut logical,
        LogicalNode {
            call: &second_call,
            inputs: PlanInputList(&second_inputs),
            scope: StepScope::PerFile,
        },
    );
    preparing::emit(&mut logical, 0.into(), second_id, 0.into());
    let program = PrepareService::new(
        builder::kernels(ryo_symbols::factory::new(Off), Off),
        ryo_symbols::factory::new(Off),
        Off,
    )
    .prepare(&logical, kind_words, &mut dict)
    .expect("prepare");
    let frozen = ryo_symbols::intern::interface::InternServicePort::freeze(
        &ryo_symbols::factory::new(Off),
        dict,
    );
    let outcome = assert_prefix_parity(&ParityRun {
        program: &program,
        root: second_id,
        tree: &tree,
        source: &source,
        base_dict: &frozen,
        kind_words,
        text_kinds: &text_kinds,
        extent: NativeExtent::Own,
        antijoin_table: None,
    });
    assert!(matches!(outcome, Err(OperatorFault::InvalidSpan)));
}

#[test]
fn prefix_negated_kind_and_false_or_preserve_invalid_span_fault() {
    let mut dict = ryo_symbols::factory::new(Off).layer(&FrozenDictionary::default());
    let kind_vocab = intern_kind_words(&mut dict);
    let kind_words = kind_vocab.vocabulary_words();
    let text_kinds = [TextCarriage::Carries; 6];
    let (tree, source) = build_invalid_invoke_span_tree();

    let cols = [0_u32, 1, 2, 3, 4].map(ColumnNumber::from);
    let tree_in = PlanInput::Tree(TreeInput {
        relation: 0.into(),
        catalog: Relation::SyntaxTree,
        slot: Count::from(0_usize),
        form: TreeForm::Elements,
        columns: &cols,
    });
    let mut logical = preparing::logical_program();
    preparing::input(&mut logical, tree_in, elements_shape());
    let base_call = OperatorCall::Base(0.into());
    let root_inputs = [tree_in];
    let base_id = preparing::node(
        &mut logical,
        LogicalNode {
            call: &base_call,
            inputs: PlanInputList(&root_inputs),
            scope: StepScope::PerFile,
        },
    );
    let sel_in = [PlanInput::Node(base_id)];
    let not_ne_call = make_id_text_select(PlanExpression::Not(Box::new(cmp(
        Comparator::NotEqual,
        col("kind"),
        lit("ident"),
    ))));
    let false_or_call = make_id_text_select(PlanExpression::Or(ExpressionPair {
        left: Box::new(PlanExpression::In(ExpressionPair {
            left: Box::new(col("text")),
            right: Box::new(PlanExpression::List(Vec::new())),
        })),
        right: Box::new(cmp(Comparator::Equal, col("kind"), lit("ident"))),
    }));
    let true_and_or_call = make_id_text_select(PlanExpression::Or(ExpressionPair {
        left: Box::new(PlanExpression::And(ExpressionPair {
            left: Box::new(PlanExpression::NotIn(ExpressionPair {
                left: Box::new(col("text")),
                right: Box::new(PlanExpression::List(Vec::new())),
            })),
            right: Box::new(cmp(Comparator::Equal, col("kind"), lit("ident"))),
        })),
        right: Box::new(cmp(Comparator::Equal, col("kind"), lit("ident"))),
    }));
    let not_ne_id = preparing::node(
        &mut logical,
        LogicalNode {
            call: &not_ne_call,
            inputs: PlanInputList(&sel_in),
            scope: StepScope::PerFile,
        },
    );
    let false_or_id = preparing::node(
        &mut logical,
        LogicalNode {
            call: &false_or_call,
            inputs: PlanInputList(&sel_in),
            scope: StepScope::PerFile,
        },
    );
    let true_and_or_id = preparing::node(
        &mut logical,
        LogicalNode {
            call: &true_and_or_call,
            inputs: PlanInputList(&sel_in),
            scope: StepScope::PerFile,
        },
    );
    preparing::emit(&mut logical, 0.into(), not_ne_id, 0.into());
    preparing::emit(&mut logical, 1.into(), false_or_id, 0.into());
    preparing::emit(&mut logical, 2.into(), true_and_or_id, 0.into());
    let program = PrepareService::new(
        builder::kernels(ryo_symbols::factory::new(Off), Off),
        ryo_symbols::factory::new(Off),
        Off,
    )
    .prepare(&logical, kind_words, &mut dict)
    .expect("prepare");
    let frozen = ryo_symbols::intern::interface::InternServicePort::freeze(
        &ryo_symbols::factory::new(Off),
        dict,
    );
    for root in [not_ne_id, false_or_id, true_and_or_id] {
        let outcome = assert_prefix_parity(&ParityRun {
            program: &program,
            root,
            tree: &tree,
            source: &source,
            base_dict: &frozen,
            kind_words,
            text_kinds: &text_kinds,
            extent: NativeExtent::Own,
            antijoin_table: None,
        });
        assert!(matches!(outcome, Err(OperatorFault::InvalidSpan)));
    }
}
