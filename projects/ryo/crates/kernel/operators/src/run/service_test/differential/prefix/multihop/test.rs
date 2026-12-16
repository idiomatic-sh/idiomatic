//! Deterministic seeded Shield A differential oracle for Wave C3c multi-hop tree-pattern prefix fusion.
#![cfg(test)]
use crate::compare::concepts::scalar_bindings::interface::ScalarBindingsServicePort as _;
use crate::compare::types::{
    Comparator, ExpressionColumn, ExpressionPair, LiteralText, PlanConstant, PlanExpression,
    PlanNumber, RowComparison, SourceAlias,
};
use crate::compare::types::{Function, FunctionCall};
use crate::file_resources::interface::FileResourcesServicePort;
use crate::file_resources::types::CapturePath;
use crate::file_resources::types::OpenFileBytes;
use crate::file_run::{factory as file_run, interface::FileRunServicePort as _};
use crate::operands::types::{
    CountMark, CountedRows, Direction, ExistsMark, ExtendedValue, OptionalColumn, ProbeMark,
    RowCondition, SelectItem, SelectSource, SelectedColumns,
};
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::errors::WithheldInput;
use crate::operator_catalog::types::{
    AntijoinArguments, AxisArguments, ExtendArguments, GroupCountArguments, OperatorCall,
    ProjectArguments, SelectArguments, SourceMatchesArguments, UnionArguments,
};
use crate::plan_inputs::interface::PlanInputsServicePort;
use crate::prefix::interface::PrefixSelectionServicePort as _;
use crate::prefix::interface::PrefixServicePort as _;
use crate::prefix_pass::interface::PrefixPassServicePort as _;
use crate::prepare::concepts::logical_program::interface::LogicalProgramServicePort as _;
use crate::prepare::interface::PrepareServicePort as _;
use crate::prepare::types::BoundObservationPlace;
use crate::prepare::types::Demand;
use crate::prepare::types::FrontierPlace;
use crate::prepare::types::HostedNumber;
use crate::prepare::types::InputNumber;
use crate::prepare::types::LogicalProgram;
use crate::prepare::types::PreparedNode;
use crate::prepare::types::{
    LogicalNode, PlanInput, PlanInputList, PreparedProgram, StepScope, TreeForm, TreeInput,
};
use crate::relation_fill::interface::RelationFillServicePort;
use crate::render_rows::interface::RenderRowsServicePort;
use crate::render_rows::types::RenderOutcome;
use crate::render_rows::types::RenderRequest;
use crate::run::interface::RunServicePort as _;
use crate::run::types::{
    FactRows, FieldWords, HeldRows, NativeExtent, NodeTable, PrefixPassInput, RunPhase,
    TextCarriage,
};
use crate::steps::schema::NodeAddress;
use crate::steps::types::PlanNodeId;
use crate::steps::types::RelationInput;
use crate::test_tables::{Store, TestTable};
use crate::test_worker as builder;
use crate::test_worker::FixtureFill;
use crate::worker_frame::interface::WorkerFrameServicePort as _;
use crate::worker_write::interface::WorkerWriteServicePort;
use instrumentation::recording::Recorder;
use instrumentation::{Instruments, Off};
use ryo_relations::catalog::types::Relation;
use ryo_symbols::intern::interface::InternServicePort;
use ryo_symbols::intern::types::Dictionary;
use ryo_symbols::lookup::types::{FrozenDictionary, TextBytes, TextId, TextLookup};
use ryo_table::table::schema::{ColumnNumber, Shape};
use ryo_table::table::types::{CellKind, CellWord, ColumnName, Count, Offset, ShapeColumn};
use ryo_tree::tree_events::interface::TreeEventsServicePort as _;
use ryo_tree::tree_read::interface::TreeReadServicePort;
use ryo_tree::tree_read::types::{EmbeddedMapping, EmbeddedText, FileColumns};
use std::path::Path;
use std::sync::Arc;

/// Deterministic xorshift64 seed for Wave C3c multi-hop differential fuzzing.
const SEED: u64 = 0x5EED_C3C0_2026_0007;

/// Synthetic grammar kinds (`0..=6`, with kind 6 aliased to `"ident"`).
const KINDS: [&str; 7] = [
    "root", "block", "call", "ident", "literal", "wrapper", "ident",
];

/// Synthetic grammar field spellings (`0..=4`; `u16::MAX` = `NO_FIELD`, `9` = out-of-bounds).
const FIELDS: [&str; 5] = ["func", "arg", "name", "body", "op"];

/// Synthetic token spellings for leaf nodes.
const SPELLINGS: &[&str] = &["alpha", "beta", "eval", "-", "==", "self", "x", ""];

/// Minimal deterministic xorshift64 PRNG.
#[derive(Clone, Copy)]
struct Rng(u64);

impl Rng {
    const fn next_u64(&mut self) -> u64 {
        let mut word = self.0;
        word ^= word << 13_u32;
        word ^= word >> 7_u32;
        word ^= word << 17_u32;
        self.0 = word;
        word
    }

    fn pick(&mut self, bound: usize) -> usize {
        if bound <= 1 {
            return 0;
        }
        usize::try_from(self.next_u64() % u64::try_from(bound).unwrap()).unwrap()
    }
}

/// No-op renderer for synthetic test resources.
struct NoopRender;

impl RenderRowsServicePort for NoopRender {
    fn render<'a>(
        &mut self,
        requests: impl Iterator<Item = RenderRequest<'a>>,
        mut each: impl FnMut(RenderOutcome) -> Result<(), OperatorFault>,
    ) -> Result<(), OperatorFault> {
        for _ in requests {
            each(RenderOutcome::NotApplicable)?;
        }
        Ok(())
    }
}

/// Synthetic `FileResourcesServicePort` holding source bytes and a worker dictionary layer.
struct MultiResources<Words> {
    /// Injected word operations.
    dictionaries: Words,
    source: Vec<u8>,
    symbols: Dictionary,
}

impl<Words: InternServicePort> FileResourcesServicePort for MultiResources<Words> {
    fn find_word(&self, text: TextBytes<'_>) -> TextLookup {
        self.dictionaries.find(&self.symbols, text)
    }
    fn intern_word(&mut self, text: TextBytes<'_>) -> TextId {
        self.dictionaries.intern(&mut self.symbols, text)
    }
    fn words(&self) -> &Dictionary {
        &self.symbols
    }

    type Render<'a> = NoopRender;
    fn symbols(&mut self) -> &mut Dictionary {
        &mut self.symbols
    }
    fn path(&self, _file: CellWord) -> TextBytes<'_> {
        b"multi.src".as_slice().into()
    }
    fn capture_path(&self, _file: CellWord) -> Result<CapturePath, OperatorFault> {
        Ok(CapturePath::from(Arc::<Path>::from(Path::new("multi.src"))))
    }
    fn absent_word(&self) -> TextId {
        TextId::from(0_u32)
    }
    fn source(&self) -> OpenFileBytes<'_> {
        self.source.as_slice().into()
    }
    fn renderer(&mut self) -> Self::Render<'_> {
        NoopRender
    }
}

/// Synthetic `PlanInputsServicePort` supporting both `Elements` (rel 0) and `Edges` (rel 1) with independent extents.
struct MultiInputs<'a, T> {
    tree: &'a T,
    file: CellWord,
    kind_words: &'a [CellWord],
    field_words: &'a [CellWord],
    text_kinds: &'a [TextCarriage],
    elem_extent: NativeExtent,
    edge_extent: NativeExtent,
    filled_edges: Option<TestTable>,
}

impl<T: TreeReadServicePort> RelationFillServicePort for FixtureFill<'_, MultiInputs<'_, T>> {
    fn fill(self, _: RelationInput, _: &Demand) -> Result<(), OperatorFault> {
        Ok(())
    }
}
impl<T: TreeReadServicePort> PlanInputsServicePort<Store> for MultiInputs<'_, T> {
    type Fill<'fill, W>
        = FixtureFill<'fill, Self>
    where
        Self: 'fill,
        W: WorkerWriteServicePort<Store = Store> + 'fill;

    type TreeReader = T::Lookup;
    fn tree_reader(&self) -> &Self::TreeReader {
        self.tree.lookup()
    }
    fn tree(&self) -> &FileColumns {
        self.tree.as_ref()
    }
    fn phase(&self) -> RunPhase<'_> {
        RunPhase::File(self.file)
    }
    fn kind_words(&self) -> &[CellWord] {
        self.kind_words
    }
    fn field_words(&self) -> FieldWords<'_> {
        FieldWords::Fixed(self.field_words)
    }
    fn native_extent(&self, relation: RelationInput) -> NativeExtent {
        match u32::from(relation) {
            0 => self.elem_extent,
            1 => self.edge_extent,
            _ => NativeExtent::Filled,
        }
    }
    fn text_kinds(&self) -> &[TextCarriage] {
        self.text_kinds
    }
    fn facts(&self, relation: RelationInput) -> FactRows<TestTable> {
        if u32::from(relation) == 1
            && let Some(tbl) = &self.filled_edges
        {
            return FactRows::Lent(tbl.clone());
        }
        FactRows::Refused(OperatorFault::MissingInput)
    }
    fn frontier(&self, _place: FrontierPlace) -> HeldRows<TestTable> {
        HeldRows::Withheld(WithheldInput::from(0_u32))
    }
    fn hosted(&self, _number: HostedNumber) -> HeldRows<TestTable> {
        HeldRows::Withheld(WithheldInput::from(0_u32))
    }
    fn supplied(&self, _number: InputNumber) -> HeldRows<TestTable> {
        HeldRows::Withheld(WithheldInput::from(0_u32))
    }
    fn observation(&self, _place: BoundObservationPlace) -> HeldRows<TestTable> {
        HeldRows::Withheld(WithheldInput::from(0_u32))
    }
}

/// Owned plan builder holding `OperatorCall`s and `Vec<PlanInput>`s so borrowed `LogicalProgram` stays valid.
struct OwnedPlan<'a> {
    elem_in: PlanInput<'a>,
    edge_in: PlanInput<'a>,
    steps: Vec<(OperatorCall, Vec<PlanInput<'a>>)>,
}

impl<'a> OwnedPlan<'a> {
    fn new(elem_cols: &'a [ColumnNumber; 5], edge_cols: &'a [ColumnNumber; 5]) -> Self {
        let elem_in = PlanInput::Tree(TreeInput {
            relation: 0.into(),
            catalog: Relation::SyntaxTree,
            slot: Count::from(0_usize),
            form: TreeForm::Elements,
            columns: elem_cols,
        });
        let edge_in = PlanInput::Tree(TreeInput {
            relation: 1.into(),
            catalog: Relation::SyntaxChild,
            slot: Count::from(1_usize),
            form: TreeForm::Edges,
            columns: edge_cols,
        });
        let mut plan = Self {
            elem_in,
            edge_in,
            steps: Vec::new(),
        };
        let _base_elem = plan.add_step(OperatorCall::Base(0.into()), vec![elem_in]);
        let _base_edge = plan.add_step(OperatorCall::Base(1.into()), vec![edge_in]);
        plan
    }

    fn base_e() -> PlanNodeId {
        PlanNodeId::from(0_u32)
    }

    fn base_c() -> PlanNodeId {
        PlanNodeId::from(1_u32)
    }

    fn add_step(&mut self, call: OperatorCall, inputs: Vec<PlanInput<'a>>) -> PlanNodeId {
        let id = PlanNodeId::from(u32::try_from(self.steps.len()).unwrap());
        self.steps.push((call, inputs));
        id
    }

    fn push_kind_filter(&mut self, kind: &str, extra_text: Option<&str>) -> PlanNodeId {
        let mut cond = cmp(Comparator::Equal, col_unaliased("kind"), lit_str(kind));
        if let Some(txt) = extra_text {
            cond = and_e(
                cond,
                cmp(Comparator::Equal, col_unaliased("text"), lit_str(txt)),
            );
        }
        let call = OperatorCall::Select(SelectArguments {
            sources: vec![SelectSource {
                step: 0.into(),
                alias: SourceAlias::Unwritten,
            }],
            columns: SelectedColumns::All,
            condition: RowCondition::Tested(cond.into()),
            probe: ProbeMark::Unmarked,
            count: CountMark::Unmarked,
        });
        self.add_step(call, vec![PlanInput::Node(Self::base_e())])
    }

    fn prepare(
        &self,
        emits: &[PlanNodeId],
        kind_words: &[CellWord],
        dict: &mut Dictionary,
    ) -> PreparedProgram {
        self.prepare_with(emits, kind_words, dict, ryo_symbols::factory::new(Off), Off)
    }

    fn prepare_with(
        &self,
        emits: &[PlanNodeId],
        kind_words: &[CellWord],
        dict: &mut Dictionary,
        words: impl InternServicePort,
        kit: impl Instruments,
    ) -> PreparedProgram {
        let builder = crate::prepare::concepts::logical_program::factory::new(kit.clone());
        let mut logical = LogicalProgram::default();
        builder.input(&mut logical, self.elem_in, elements_shape());
        builder.input(&mut logical, self.edge_in, edges_shape());
        for (call, inputs) in &self.steps {
            let _node_id = builder.node(
                &mut logical,
                LogicalNode {
                    call,
                    inputs: PlanInputList(inputs.as_slice()),
                    scope: StepScope::PerFile,
                },
            );
        }
        for (idx, &root) in emits.iter().enumerate() {
            builder.emit(
                &mut logical,
                u32::try_from(idx).unwrap().into(),
                root,
                0.into(),
            );
        }
        builder::planner(
            builder::kernels(words.clone(), kit.clone()),
            words.clone(),
            builder::relation_catalog(kit.clone()),
            builder::prefix_compiler(words, kit.clone()),
            kit,
        )
        .prepare(&logical, kind_words, dict)
        .expect("prepare multihop")
    }
}

fn elements_shape() -> Shape {
    Shape::from(vec![
        ShapeColumn {
            name: ColumnName::from(String::from("id")),
            kind: CellKind::Node,
        },
        ShapeColumn {
            name: ColumnName::from(String::from("kind")),
            kind: CellKind::Symbol,
        },
        ShapeColumn {
            name: ColumnName::from(String::from("text")),
            kind: CellKind::Symbol,
        },
        ShapeColumn {
            name: ColumnName::from(String::from("file")),
            kind: CellKind::File,
        },
        ShapeColumn {
            name: ColumnName::from(String::from("span")),
            kind: CellKind::Span,
        },
    ])
}

fn edges_shape() -> Shape {
    Shape::from(vec![
        ShapeColumn {
            name: ColumnName::from(String::from("parent")),
            kind: CellKind::Node,
        },
        ShapeColumn {
            name: ColumnName::from(String::from("child")),
            kind: CellKind::Node,
        },
        ShapeColumn {
            name: ColumnName::from(String::from("ordinal")),
            kind: CellKind::Number,
        },
        ShapeColumn {
            name: ColumnName::from(String::from("field")),
            kind: CellKind::Symbol,
        },
        ShapeColumn {
            name: ColumnName::from(String::from("file")),
            kind: CellKind::File,
        },
    ])
}

fn col_unaliased(name: &str) -> PlanExpression {
    PlanExpression::Column(ExpressionColumn {
        alias: SourceAlias::Unwritten,
        column: ColumnName::from(String::from(name)),
    })
}

fn col_aliased(alias: &str, name: &str) -> PlanExpression {
    PlanExpression::Column(ExpressionColumn {
        alias: SourceAlias::Written(String::from(alias).into()),
        column: ColumnName::from(String::from(name)),
    })
}

fn lit_str(text: &str) -> PlanExpression {
    PlanExpression::Literal(PlanConstant::Text(String::from(text).into()))
}

fn cmp(op: Comparator, left: PlanExpression, right: PlanExpression) -> PlanExpression {
    PlanExpression::Compare(RowComparison {
        comparator: op,
        left: Box::new(left),
        right: Box::new(right),
    })
}

fn and_e(left: PlanExpression, right: PlanExpression) -> PlanExpression {
    PlanExpression::And(ExpressionPair {
        left: Box::new(left),
        right: Box::new(right),
    })
}

fn or_e(left: PlanExpression, right: PlanExpression) -> PlanExpression {
    PlanExpression::Or(ExpressionPair {
        left: Box::new(left),
        right: Box::new(right),
    })
}

fn listed(items: Vec<SelectItem>) -> SelectedColumns {
    SelectedColumns::Items(items.into())
}

fn sel_item(expr: PlanExpression, name: &str) -> SelectItem {
    SelectItem {
        value: expr,
        name: ColumnName::from(String::from(name)),
    }
}

fn intern_vocab(dict: &mut Dictionary, names: &[&str]) -> TestTable {
    let fixture_words = ryo_symbols::factory::new(Off);
    TestTable::vocabulary(names.iter().map(|&name| {
        CellWord::from(u64::from(u32::from(
            fixture_words.intern(dict, name.as_bytes().into()),
        )))
    }))
}

/// Extract sorted canonical multiset rows resolving `Symbol` columns via `dict`.
fn extract_canonical_rows(
    table_val: NodeTable<TestTable>,
    shape: &Shape,
    dict: &Dictionary,
) -> Vec<Vec<String>> {
    let NodeTable::Materialized(tbl) = table_val else {
        return Vec::new();
    };
    let cols = shape.as_ref();
    let mut rows: Vec<Vec<String>> = tbl
        .rows_as_words()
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
                    CellKind::Node
                    | CellKind::Symbol
                    | CellKind::File
                    | CellKind::Span
                    | CellKind::Number
                    | CellKind::Flag => format!("{word}"),
                })
                .collect()
        })
        .collect();
    rows.sort();
    rows
}

struct MultiParityRun<'a, T> {
    program: &'a PreparedProgram,
    root: PlanNodeId,
    tree: &'a T,
    source: &'a [u8],
    base_dict: &'a FrozenDictionary,
    kind_words: &'a [CellWord],
    field_words: &'a [CellWord],
    text_kinds: &'a [TextCarriage],
    elem_extent: NativeExtent,
    edge_extent: NativeExtent,
    filled_edges: Option<TestTable>,
}

/// Execute `run.root` with prefix ON vs OFF and assert identical multiset rows or faults.
fn assert_multihop_parity(
    run: &MultiParityRun<'_, impl TreeReadServicePort>,
) -> Result<Vec<Vec<String>>, OperatorFault> {
    assert_multihop_parity_with_instruments(run, Off)
}

fn assert_multihop_parity_with_instruments(
    run: &MultiParityRun<'_, impl TreeReadServicePort>,
    instruments: impl Instruments,
) -> Result<Vec<Vec<String>>, OperatorFault> {
    let prefix = builder::prefix(instruments.clone(), run.tree);
    let kernels = builder::kernels(ryo_symbols::factory::new(Off), Off);
    let functions = kernels.selected_functions().clone();
    let mut buf_on = crate::run::factory::new(
        crate::run_driver::factory::new(
            kernels,
            crate::stops::factory::new(
                crate::stops::concepts::decision::factory::new(
                    builder::evaluation(functions, &instruments),
                    crate::stops::concepts::sets::factory::new(instruments.clone()),
                    instruments.clone(),
                ),
                prefix.clone(),
                &instruments,
            ),
            builder::evaluator(instruments.clone()),
            instruments.clone(),
        ),
        Store::<false>::default(),
        instruments,
    );
    let shape = PreparedNode::from((run.program, run.root)).shape;

    let mut res_on = MultiResources {
        dictionaries: ryo_symbols::factory::new(Off),
        source: run.source.to_vec(),
        symbols: ryo_symbols::factory::new(Off).layer(run.base_dict),
    };
    let mut in_on = MultiInputs {
        tree: run.tree,
        file: CellWord::from(11_u64),
        kind_words: run.kind_words,
        field_words: run.field_words,
        text_kinds: run.text_kinds,
        elem_extent: run.elem_extent,
        edge_extent: run.edge_extent,
        filled_edges: run.filled_edges.clone(),
    };
    let mut selection = buf_on.selection();
    selection.begin_active_selection();
    selection.activate_root(run.program, run.root);
    crate::file_loans::prefix_pass(selection, |rel| match u32::from(rel) {
        0 => run.elem_extent,
        1 => run.edge_extent,
        _ => NativeExtent::Filled,
    })
    .execute_active_pass(
        run.program,
        &PrefixPassInput {
            tree: run.tree.as_ref(),
            source: OpenFileBytes::from(run.source),
            kind_words: run.kind_words,
            field_words: run.field_words,
            text_kinds: run.text_kinds,
        },
    );
    let out_on = file_run::new(&mut buf_on, &mut in_on, &mut res_on).run(run.program, run.root);
    let out_on =
        out_on.map(|()| extract_canonical_rows(buf_on.table(run.root), shape, &res_on.symbols));

    let mut res_off = MultiResources {
        dictionaries: ryo_symbols::factory::new(Off),
        source: run.source.to_vec(),
        symbols: ryo_symbols::factory::new(Off).layer(run.base_dict),
    };
    let mut in_off = MultiInputs {
        tree: run.tree,
        file: CellWord::from(11_u64),
        kind_words: run.kind_words,
        field_words: run.field_words,
        text_kinds: run.text_kinds,
        elem_extent: run.elem_extent,
        edge_extent: run.edge_extent,
        filled_edges: run.filled_edges.clone(),
    };
    let kernels = builder::kernels(ryo_symbols::factory::new(Off), Off);
    let functions = kernels.selected_functions().clone();
    let mut buf_off = crate::run::factory::new(
        crate::run_driver::factory::new(
            kernels,
            crate::stops::factory::new(
                crate::stops::concepts::decision::factory::new(
                    builder::evaluation(functions, &Off),
                    crate::stops::concepts::sets::factory::new(Off),
                    Off,
                ),
                builder::prefix(Off, run.tree),
                &Off,
            ),
            builder::evaluator(Off),
            Off,
        ),
        Store::<false>::default(),
        Off,
    );
    let out_off = file_run::new(&mut buf_off, &mut in_off, &mut res_off).run(run.program, run.root);
    let out_off =
        out_off.map(|()| extract_canonical_rows(buf_off.table(run.root), shape, &res_off.symbols));

    assert_eq!(
        out_on, out_off,
        "Wave C3c multi-hop prefix ON vs OFF diverged for root {:?}",
        run.root
    );
    out_on
}

/// Build a synthetic multi-level `FileTree` with varied fields, `NO_FIELD`, decoded tokens, and embedded segment.
fn build_multihop_tree(rng: &mut Rng, add_embedded: bool) -> (impl TreeReadServicePort, Vec<u8>) {
    let mut source = Vec::new();
    let mut spans = Vec::new();
    for spelling in SPELLINGS {
        let start = u32::try_from(source.len()).unwrap();
        source.extend_from_slice(spelling.as_bytes());
        let end = u32::try_from(source.len()).unwrap();
        source.push(b' ');
        spans.push((Offset::from(start), Offset::from(end)));
    }
    let total_end = Offset::from(u32::try_from(source.len()).unwrap());

    let pick_field = |prng: &mut Rng| -> u16 {
        match prng.pick(8) {
            0..=4 => u16::try_from(prng.pick(FIELDS.len())).unwrap(),
            5 | 6 => u16::MAX, // NO_FIELD
            _ => 9_u16,        // out-of-bounds field code -> empty string ""
        }
    };

    let mut tree = builder::empty_tree();
    let sink = tree.writer(Count::from(48_usize));
    sink.enter_node(0_u16.into(), u16::MAX.into(), Offset::from(0));
    let blocks = 2 + rng.pick(3);
    for _ in 0..blocks {
        let b_field = pick_field(rng);
        let b_kind = 1_u16 + u16::try_from(rng.pick(2)).unwrap(); // block or call
        sink.enter_node(b_kind.into(), b_field.into(), Offset::from(0));
        let children = 1 + rng.pick(4);
        for _ in 0..children {
            let c_field = pick_field(rng);
            if rng.pick(3) == 0 {
                let mid_kind = if rng.pick(2) == 0 { 2_u16 } else { 5_u16 };
                sink.enter_node(mid_kind.into(), c_field.into(), Offset::from(0));
                let g_count = 1 + rng.pick(3);
                for _ in 0..g_count {
                    let g_field = pick_field(rng);
                    let g_kind = match rng.pick(4) {
                        0 => 3_u16,
                        1 => 4_u16,
                        2 => 6_u16,
                        _ => 2_u16,
                    };
                    let (st, en) = spans[rng.pick(spans.len())];
                    if rng.pick(5) == 0 {
                        sink.decoded_token(g_kind.into(), g_field.into(), st, en, "eval".into());
                    } else {
                        sink.token(g_kind.into(), g_field.into(), st, en);
                    }
                }
                sink.leave_node(total_end);
            } else {
                let leaf_kind = match rng.pick(3) {
                    0 => 3_u16,
                    1 => 4_u16,
                    _ => 6_u16,
                };
                let (st, en) = spans[rng.pick(spans.len())];
                sink.token(leaf_kind.into(), c_field.into(), st, en);
            }
        }
        sink.leave_node(total_end);
    }
    sink.leave_node(total_end);

    if add_embedded {
        let embedded_text = std::str::from_utf8(&source).unwrap_or("");
        let _emb = sink.embed(
            1_u32.into(),
            EmbeddedText {
                text: embedded_text.into(),
                mapping: EmbeddedMapping::Exact(Offset::from(0)),
            },
        );
        sink.enter_node(2_u16.into(), 3_u16.into(), Offset::from(0));
        let (st, en) = spans[0];
        sink.token(3_u16.into(), 0_u16.into(), st, en);
        sink.leave_node(en);
    }
    let _done = sink.finished();
    (tree, source)
}

fn pick_field_cond(rng: &mut Rng, alias: &str) -> PlanExpression {
    let f1 = FIELDS[rng.pick(FIELDS.len())];
    let f2 = FIELDS[rng.pick(FIELDS.len())];
    match rng.pick(5) {
        0 => cmp(Comparator::Equal, col_aliased(alias, "field"), lit_str(f1)),
        1 => cmp(
            Comparator::NotEqual,
            col_aliased(alias, "field"),
            lit_str(f1),
        ),
        2 => or_e(
            cmp(Comparator::Equal, col_aliased(alias, "field"), lit_str(f1)),
            cmp(Comparator::Equal, col_aliased(alias, "field"), lit_str(f2)),
        ),
        3 => cmp(Comparator::Equal, col_aliased(alias, "field"), lit_str("")),
        _ => PlanExpression::NotIn(ExpressionPair {
            left: Box::new(col_aliased(alias, "field")),
            right: Box::new(PlanExpression::List(vec![lit_str(f1), lit_str(f2)])),
        }),
    }
}

fn select_pair_call(
    l_alias: &str,
    r_alias: &str,
    cols: Vec<SelectItem>,
    cond: PlanExpression,
    probe: ProbeMark,
) -> OperatorCall {
    OperatorCall::Select(SelectArguments {
        sources: vec![
            SelectSource {
                step: 0.into(),
                alias: SourceAlias::Written(l_alias.to_owned().into()),
            },
            SelectSource {
                step: 1.into(),
                alias: SourceAlias::Written(r_alias.to_owned().into()),
            },
        ],
        columns: listed(cols),
        condition: RowCondition::Tested(cond.into()),
        probe,
        count: CountMark::Unmarked,
    })
}

fn fuzz_case_two_hop(
    plan: &mut OwnedPlan<'_>,
    k_parent: &str,
    k_leaf: &str,
    maybe_text: Option<&str>,
) -> PlanNodeId {
    let base_c = OwnedPlan::base_c();
    let p_node = plan.push_kind_filter(k_parent, None);
    let g_node = plan.push_kind_filter(k_leaf, maybe_text);
    let hop1 = plan.add_step(
        select_pair_call(
            "p",
            "e",
            vec![
                sel_item(col_aliased("p", "id"), "parent"),
                sel_item(col_aliased("e", "child"), "mid"),
            ],
            cmp(
                Comparator::Equal,
                col_aliased("p", "id"),
                col_aliased("e", "parent"),
            ),
            ProbeMark::Unmarked,
        ),
        vec![PlanInput::Node(p_node), PlanInput::Node(base_c)],
    );
    let hop2 = plan.add_step(
        select_pair_call(
            "l",
            "e",
            vec![
                sel_item(col_aliased("l", "parent"), "parent"),
                sel_item(col_aliased("l", "mid"), "mid"),
                sel_item(col_aliased("e", "child"), "grand"),
            ],
            cmp(
                Comparator::Equal,
                col_aliased("l", "mid"),
                col_aliased("e", "parent"),
            ),
            ProbeMark::Unmarked,
        ),
        vec![PlanInput::Node(hop1), PlanInput::Node(base_c)],
    );
    plan.add_step(
        select_pair_call(
            "l",
            "g",
            vec![
                sel_item(col_aliased("l", "parent"), "parent"),
                sel_item(col_aliased("g", "id"), "grand"),
                sel_item(col_aliased("g", "span"), "span"),
            ],
            cmp(
                Comparator::Equal,
                col_aliased("l", "grand"),
                col_aliased("g", "id"),
            ),
            ProbeMark::Unmarked,
        ),
        vec![PlanInput::Node(hop2), PlanInput::Node(g_node)],
    )
}

fn fuzz_case_hops(
    family: usize,
    plan: &mut OwnedPlan<'_>,
    rng: &mut Rng,
    k_parent: &str,
    k_leaf: &str,
    maybe_text: Option<&str>,
) -> PlanNodeId {
    let base_c = OwnedPlan::base_c();
    match family {
        0 => {
            let kids = plan.push_kind_filter(k_leaf, maybe_text);
            let cond = and_e(
                and_e(
                    cmp(
                        Comparator::Equal,
                        col_aliased("l", "child"),
                        col_aliased("r", "id"),
                    ),
                    cmp(
                        Comparator::Equal,
                        col_aliased("l", "file"),
                        col_aliased("r", "file"),
                    ),
                ),
                pick_field_cond(rng, "l"),
            );
            plan.add_step(
                select_pair_call(
                    "l",
                    "r",
                    vec![
                        sel_item(col_aliased("l", "parent"), "parent"),
                        sel_item(col_aliased("r", "id"), "child"),
                        sel_item(col_aliased("l", "ordinal"), "ordinal"),
                        sel_item(col_aliased("l", "field"), "field"),
                        sel_item(col_aliased("r", "text"), "text"),
                    ],
                    cond,
                    ProbeMark::Unmarked,
                ),
                vec![PlanInput::Node(base_c), PlanInput::Node(kids)],
            )
        }
        1 => {
            let parents = plan.push_kind_filter(k_parent, None);
            let cond = and_e(
                cmp(
                    Comparator::Equal,
                    col_aliased("l", "id"),
                    col_aliased("r", "parent"),
                ),
                pick_field_cond(rng, "r"),
            );
            let joined = plan.add_step(
                select_pair_call(
                    "l",
                    "r",
                    vec![
                        sel_item(col_aliased("l", "id"), "id"),
                        sel_item(col_aliased("r", "child"), "child"),
                        sel_item(col_aliased("r", "ordinal"), "ordinal"),
                    ],
                    cond,
                    ProbeMark::Unmarked,
                ),
                vec![PlanInput::Node(parents), PlanInput::Node(base_c)],
            );
            if rng.pick(2) == 0 {
                plan.add_step(
                    OperatorCall::Project(ProjectArguments {
                        from: 0.into(),
                        columns: vec![ColumnName::from(String::from("id"))],
                    }),
                    vec![PlanInput::Node(joined)],
                )
            } else {
                joined
            }
        }
        _ => fuzz_case_two_hop(plan, k_parent, k_leaf, maybe_text),
    }
}

fn fuzz_case_two_hop_antijoin(
    plan: &mut OwnedPlan<'_>,
    p_node: PlanNodeId,
    k_leaf: &str,
) -> PlanNodeId {
    let base_e = OwnedPlan::base_e();
    let base_c = OwnedPlan::base_c();
    let leaf_rhs = plan.add_step(
        select_pair_call(
            "e",
            "n",
            vec![sel_item(col_aliased("e", "parent"), "mid")],
            and_e(
                cmp(
                    Comparator::Equal,
                    col_aliased("e", "child"),
                    col_aliased("n", "id"),
                ),
                cmp(Comparator::Equal, col_aliased("n", "kind"), lit_str(k_leaf)),
            ),
            ProbeMark::Unmarked,
        ),
        vec![PlanInput::Node(base_c), PlanInput::Node(base_e)],
    );
    let two_hop_rhs = plan.add_step(
        select_pair_call(
            "e",
            "r",
            vec![sel_item(col_aliased("e", "parent"), "id")],
            cmp(
                Comparator::Equal,
                col_aliased("e", "child"),
                col_aliased("r", "mid"),
            ),
            ProbeMark::Unmarked,
        ),
        vec![PlanInput::Node(base_c), PlanInput::Node(leaf_rhs)],
    );
    plan.add_step(
        OperatorCall::Antijoin(AntijoinArguments {
            left: 0.into(),
            right: 1.into(),
            left_on: vec![ColumnName::from(String::from("id"))],
            right_on: vec![ColumnName::from(String::from("id"))],
        }),
        vec![PlanInput::Node(p_node), PlanInput::Node(two_hop_rhs)],
    )
}

fn fuzz_case_probes(
    family: usize,
    plan: &mut OwnedPlan<'_>,
    rng: &mut Rng,
    k_parent: &str,
    k_leaf: &str,
) -> PlanNodeId {
    let base_c = OwnedPlan::base_c();
    let p_node = plan.push_kind_filter(k_parent, None);
    match family {
        3 | 4 => {
            let f_edges = plan.add_step(
                OperatorCall::Select(SelectArguments {
                    sources: vec![SelectSource {
                        step: 0.into(),
                        alias: SourceAlias::Written("e".to_owned().into()),
                    }],
                    columns: listed(vec![
                        sel_item(col_aliased("e", "parent"), "parent"),
                        sel_item(
                            col_aliased("e", if family == 3 { "child" } else { "file" }),
                            if family == 3 { "child" } else { "file" },
                        ),
                    ]),
                    condition: RowCondition::Tested(pick_field_cond(rng, "e").into()),
                    probe: ProbeMark::Unmarked,
                    count: CountMark::Unmarked,
                }),
                vec![PlanInput::Node(base_c)],
            );
            if family == 3 {
                plan.add_step(
                    select_pair_call(
                        "p",
                        "e",
                        vec![
                            sel_item(col_aliased("p", "id"), "id"),
                            sel_item(col_aliased("p", "file"), "file"),
                        ],
                        cmp(
                            Comparator::Equal,
                            col_aliased("p", "id"),
                            col_aliased("e", "parent"),
                        ),
                        ProbeMark::Probed(1.into()),
                    ),
                    vec![PlanInput::Node(p_node), PlanInput::Node(f_edges)],
                )
            } else {
                plan.add_step(
                    OperatorCall::Antijoin(AntijoinArguments {
                        left: 0.into(),
                        right: 1.into(),
                        left_on: vec![
                            ColumnName::from(String::from("id")),
                            ColumnName::from(String::from("file")),
                        ],
                        right_on: vec![
                            ColumnName::from(String::from("parent")),
                            ColumnName::from(String::from("file")),
                        ],
                    }),
                    vec![PlanInput::Node(p_node), PlanInput::Node(f_edges)],
                )
            }
        }
        _ => fuzz_case_two_hop_antijoin(plan, p_node, k_leaf),
    }
}

fn fuzz_case_sibling_antijoin(
    plan: &mut OwnedPlan<'_>,
    rng: &mut Rng,
    k_parent: &str,
) -> PlanNodeId {
    let base_c = OwnedPlan::base_c();
    let p_node = plan.push_kind_filter(k_parent, None);
    let kids = plan.add_step(
        select_pair_call(
            "e",
            "p",
            vec![
                sel_item(col_aliased("e", "parent"), "statement"),
                sel_item(col_aliased("e", "child"), "item"),
                sel_item(col_aliased("e", "ordinal"), "ordinal"),
            ],
            cmp(
                Comparator::Equal,
                col_aliased("e", "parent"),
                col_aliased("p", "id"),
            ),
            ProbeMark::Unmarked,
        ),
        vec![PlanInput::Node(base_c), PlanInput::Node(p_node)],
    );
    let later = plan.add_step(
        select_pair_call(
            "l",
            "r",
            vec![
                sel_item(col_aliased("l", "statement"), "statement"),
                sel_item(col_aliased("l", "item"), "earlier"),
            ],
            and_e(
                cmp(
                    Comparator::Equal,
                    col_aliased("l", "statement"),
                    col_aliased("r", "statement"),
                ),
                cmp(
                    Comparator::Greater,
                    col_aliased("r", "ordinal"),
                    col_aliased("l", "ordinal"),
                ),
            ),
            ProbeMark::Unmarked,
        ),
        vec![PlanInput::Node(kids), PlanInput::Node(kids)],
    );
    if rng.pick(2) == 0 {
        plan.add_step(
            OperatorCall::Antijoin(AntijoinArguments {
                left: 0.into(),
                right: 1.into(),
                left_on: vec![
                    ColumnName::from(String::from("statement")),
                    ColumnName::from(String::from("item")),
                ],
                right_on: vec![
                    ColumnName::from(String::from("statement")),
                    ColumnName::from(String::from("earlier")),
                ],
            }),
            vec![PlanInput::Node(kids), PlanInput::Node(later)],
        )
    } else {
        later
    }
}

fn fuzz_case_sibling_axis(
    family: usize,
    plan: &mut OwnedPlan<'_>,
    rng: &mut Rng,
    k_parent: &str,
    k_mid: &str,
    k_leaf: &str,
    maybe_text: Option<&str>,
) -> PlanNodeId {
    let base_c = OwnedPlan::base_c();
    match family {
        6 => fuzz_case_sibling_antijoin(plan, rng, k_parent),
        7 => {
            let starts = plan.push_kind_filter(k_leaf, maybe_text);
            let domain = plan.push_kind_filter(k_parent, None);
            let dir = if rng.pick(2) == 0 {
                Direction::Ancestor
            } else {
                Direction::NearestAncestor
            };
            let exists = if rng.pick(2) == 0 {
                ExistsMark::Unmarked
            } else {
                ExistsMark::Marked
            };
            let axis_id = plan.add_step(
                OperatorCall::Axis(AxisArguments {
                    from: 0.into(),
                    relation: 1.into(),
                    direction: dir,
                    domain: 2.into(),
                    exists,
                }),
                vec![
                    PlanInput::Node(starts),
                    PlanInput::Node(base_c),
                    PlanInput::Node(domain),
                ],
            );
            if rng.pick(2) == 0 {
                plan.add_step(
                    OperatorCall::Antijoin(AntijoinArguments {
                        left: 0.into(),
                        right: 1.into(),
                        left_on: vec![ColumnName::from(String::from("id"))],
                        right_on: vec![ColumnName::from(String::from("id"))],
                    }),
                    vec![PlanInput::Node(starts), PlanInput::Node(axis_id)],
                )
            } else {
                axis_id
            }
        }
        _ => {
            let starts = plan.push_kind_filter(k_mid, None);
            let domain = plan.push_kind_filter(k_leaf, None);
            let dir = match rng.pick(5) {
                0 => Direction::Parent,
                1 => Direction::Child,
                2 => Direction::NextSibling,
                3 => Direction::PreviousSibling,
                _ => Direction::Descendant,
            };
            let exists = if rng.pick(2) == 0 {
                ExistsMark::Unmarked
            } else {
                ExistsMark::Marked
            };
            plan.add_step(
                OperatorCall::Axis(AxisArguments {
                    from: 0.into(),
                    relation: 1.into(),
                    direction: dir,
                    domain: 2.into(),
                    exists,
                }),
                vec![
                    PlanInput::Node(starts),
                    PlanInput::Node(base_c),
                    PlanInput::Node(domain),
                ],
            )
        }
    }
}

#[test]
fn shield_a_multihop_prefix_differential_oracle_300_plans() {
    let fixture_words = ryo_symbols::factory::new(Off);
    let mut rng = Rng(SEED);
    let mut non_empty = 0_usize;
    let mut empty = 0_usize;
    let mut total_compiled = 0_usize;
    let elem_cols = [0_u32, 1, 2, 3, 4].map(ColumnNumber::from);
    let edge_cols = [0_u32, 1, 2, 3, 4].map(ColumnNumber::from);
    let text_kinds = [
        TextCarriage::Omitted,
        TextCarriage::Omitted,
        TextCarriage::Omitted,
        TextCarriage::Carries,
        TextCarriage::Carries,
        TextCarriage::Omitted,
        TextCarriage::Carries,
    ];

    for case_idx in 0..300_usize {
        let mut dict = fixture_words.layer(&FrozenDictionary::default());
        let (kv, fv) = (
            intern_vocab(&mut dict, &KINDS),
            intern_vocab(&mut dict, &FIELDS),
        );
        let (kind_words, field_words) = (kv.vocabulary_words(), fv.vocabulary_words());
        let _empty_sym = fixture_words.intern(&mut dict, [].as_slice().into());
        let add_embedded = case_idx % 4 == 0;
        let (tree, source) = build_multihop_tree(&mut rng, add_embedded);
        let extent = if add_embedded && rng.pick(2) == 0 {
            NativeExtent::Whole
        } else {
            NativeExtent::Own
        };

        let mut plan = OwnedPlan::new(&elem_cols, &edge_cols);
        let k_parent = KINDS[1 + rng.pick(2)];
        let k_mid = KINDS[2 + rng.pick(4)];
        let k_leaf = KINDS[3 + rng.pick(2)];
        let maybe_text = (rng.pick(3) == 0).then(|| SPELLINGS[rng.pick(SPELLINGS.len())]);

        let family = case_idx % 9;
        let root = match family {
            0..=2 => fuzz_case_hops(family, &mut plan, &mut rng, k_parent, k_leaf, maybe_text),
            3..=5 => fuzz_case_probes(family, &mut plan, &mut rng, k_parent, k_leaf),
            _ => fuzz_case_sibling_axis(
                family, &mut plan, &mut rng, k_parent, k_mid, k_leaf, maybe_text,
            ),
        };

        let program = plan.prepare(&[root], kind_words, &mut dict);
        let compiled = usize::from(builder::prefix(Off, &tree).compiled_matcher_count(&program));
        assert!(
            compiled > 0,
            "case {case_idx} failed to compile any prefix matcher"
        );
        total_compiled += compiled;
        let frozen = fixture_words.freeze(dict);
        let out = assert_multihop_parity(&MultiParityRun {
            program: &program,
            root,
            tree: &tree,
            source: &source,
            base_dict: &frozen,
            kind_words,
            field_words,
            text_kinds: &text_kinds,
            elem_extent: extent,
            edge_extent: extent,
            filled_edges: None,
        })
        .expect("multihop parity ok");
        if out.is_empty() {
            empty += 1;
        } else {
            non_empty += 1;
        }
    }
    assert!(non_empty >= 40, "expected >= 40 non-empty, got {non_empty}");
    assert!(empty >= 40, "expected >= 40 empty, got {empty}");
    assert!(total_compiled >= 300);
}

fn build_two_ident_call_tree(second_end: u32) -> impl TreeReadServicePort {
    let mut tree = builder::empty_tree();
    let sink = tree.writer(Count::from(6_usize));
    sink.enter_node(0_u16.into(), u16::MAX.into(), Offset::from(0));
    sink.enter_node(2_u16.into(), 0_u16.into(), Offset::from(0));
    sink.token(3_u16.into(), 0_u16.into(), Offset::from(0), Offset::from(4));
    sink.token(
        3_u16.into(),
        1_u16.into(),
        Offset::from(5),
        Offset::from(second_end),
    );
    sink.leave_node(Offset::from(7));
    sink.leave_node(Offset::from(7));
    let _done = sink.finished();
    tree
}

#[test]
fn prepared_prefix_and_worker_share_observations_and_literal_words() {
    let kit = Recorder::default();
    let words = ryo_symbols::factory::new(kit.clone());
    let mut dict = words.layer(&FrozenDictionary::default());
    // Shift all grammar ids so that a freshly initialized dictionary would disagree.
    let _prior = words.intern(&mut dict, b"prior".as_slice().into());
    let kinds = intern_vocab(&mut dict, &KINDS);
    let fields = intern_vocab(&mut dict, &FIELDS);
    let kind_words = kinds.vocabulary_words();
    let columns = [0_u32, 1, 2, 3, 4].map(ColumnNumber::from);
    let mut plan = OwnedPlan::new(&columns, &columns);
    let condition = and_e(
        cmp(Comparator::Equal, col_unaliased("kind"), lit_str("ident")),
        PlanExpression::Call(FunctionCall {
            function: Function::GlobAny,
            arguments: vec![
                col_unaliased("text"),
                PlanExpression::List(vec![lit_str("ev*")]),
            ],
        }),
    );
    let matching = plan.add_step(
        OperatorCall::Select(SelectArguments {
            sources: vec![SelectSource {
                step: 0.into(),
                alias: SourceAlias::Unwritten,
            }],
            columns: SelectedColumns::All,
            condition: RowCondition::Tested(condition.into()),
            probe: ProbeMark::Unmarked,
            count: CountMark::Unmarked,
        }),
        vec![PlanInput::Node(OwnedPlan::base_e())],
    );
    let root = plan.add_step(
        select_pair_call(
            "edge",
            "token",
            vec![
                sel_item(col_aliased("token", "text"), "name"),
                sel_item(col_aliased("edge", "field"), "field"),
            ],
            cmp(
                Comparator::Equal,
                col_aliased("edge", "child"),
                col_aliased("token", "id"),
            ),
            ProbeMark::Unmarked,
        ),
        vec![
            PlanInput::Node(OwnedPlan::base_c()),
            PlanInput::Node(matching),
        ],
    );
    let program = plan.prepare_with(&[root], kind_words, &mut dict, words.clone(), kit.clone());
    assert_prefix_bound(&program, root);
    let frozen = words.freeze(dict);
    let tree = build_two_ident_call_tree(7);
    let rows = assert_multihop_parity_with_instruments(
        &MultiParityRun {
            program: &program,
            root,
            tree: &tree,
            source: b"eval ok",
            base_dict: &frozen,
            kind_words,
            field_words: fields.vocabulary_words(),
            text_kinds: &DEFAULT_TEXT_KINDS,
            elem_extent: NativeExtent::Own,
            edge_extent: NativeExtent::Own,
            filled_edges: None,
        },
        kit.clone(),
    )
    .expect("evaluate the prepared tree pattern");
    assert_eq!(rows, [vec!["S:eval", "S:func"]]);
    let recording = kit.snapshot().expect("worker closed all spans");
    let points = &recording.threads[&std::thread::current().id()].points;
    for name in [
        "operators.prepare",
        "ryo_operators::compare::concepts::glob_matching::service::compile_globs",
        "ryo_operators::prepare::concepts::prefix::service::compile_program",
        "ryo_operators::prepare::concepts::prefix_joins::service::compile_select_pair",
        "ryo_operators::prepare::concepts::prefix_fields::service::bind_nodes",
        "ryo_operators::run::concepts::prefix_eval::service::run_active_pass",
    ] {
        assert_eq!(points.get(name).map(|point| point.calls), Some(1), "{name}");
    }
}

#[test]
fn multihop_root_self_parenting_and_no_field_exact_parity() {
    let fixture_words = ryo_symbols::factory::new(Off);
    let mut dict = fixture_words.layer(&FrozenDictionary::default());
    let kv = intern_vocab(&mut dict, &KINDS);
    let fv = intern_vocab(&mut dict, &FIELDS);
    let (kind_words, field_words) = (kv.vocabulary_words(), fv.vocabulary_words());
    let _empty_sym = fixture_words.intern(&mut dict, [].as_slice().into());
    let text_kinds = [TextCarriage::Omitted; 7];

    // Root node 0 has `kind = "block"` (self-parented!), child 1 has `NO_FIELD`, child 2 has `field = "func"`.
    let source = b"ab".to_vec();
    let mut tree = builder::empty_tree();
    let sink = tree.writer(Count::from(4_usize));
    sink.enter_node(1_u16.into(), u16::MAX.into(), Offset::from(0));
    sink.token(
        3_u16.into(),
        u16::MAX.into(),
        Offset::from(0),
        Offset::from(1),
    );
    sink.token(3_u16.into(), 0_u16.into(), Offset::from(1), Offset::from(2));
    sink.leave_node(Offset::from(2));
    let _done = sink.finished();

    let elem_cols = [0_u32, 1, 2, 3, 4].map(ColumnNumber::from);
    let edge_cols = [0_u32, 1, 2, 3, 4].map(ColumnNumber::from);
    let mut plan = OwnedPlan::new(&elem_cols, &edge_cols);
    let base_c = OwnedPlan::base_c();
    let blocks = plan.push_kind_filter("block", None);
    let idents = plan.push_kind_filter("ident", None);

    let root_parent = plan.add_step(
        select_pair_call(
            "e",
            "b",
            vec![sel_item(col_aliased("e", "parent"), "parent")],
            cmp(
                Comparator::Equal,
                col_aliased("e", "child"),
                col_aliased("b", "id"),
            ),
            ProbeMark::Unmarked,
        ),
        vec![PlanInput::Node(base_c), PlanInput::Node(blocks)],
    );

    let no_field_node = plan.add_step(
        select_pair_call(
            "e",
            "i",
            vec![
                sel_item(col_aliased("i", "id"), "id"),
                sel_item(col_aliased("e", "field"), "field"),
            ],
            and_e(
                cmp(
                    Comparator::Equal,
                    col_aliased("e", "child"),
                    col_aliased("i", "id"),
                ),
                cmp(
                    Comparator::NotEqual,
                    col_aliased("e", "field"),
                    lit_str("func"),
                ),
            ),
            ProbeMark::Unmarked,
        ),
        vec![PlanInput::Node(base_c), PlanInput::Node(idents)],
    );

    let program = plan.prepare(&[root_parent, no_field_node], kind_words, &mut dict);
    for root in [root_parent, no_field_node] {
        assert_prefix_bound(&program, root);
    }
    let frozen = fixture_words.freeze(dict);

    let root_rows = assert_multihop_parity(&MultiParityRun {
        program: &program,
        root: root_parent,
        tree: &tree,
        source: &source,
        base_dict: &frozen,
        kind_words,
        field_words,
        text_kinds: &text_kinds,
        elem_extent: NativeExtent::Own,
        edge_extent: NativeExtent::Own,
        filled_edges: None,
    })
    .expect("root_parent ok");
    assert_eq!(root_rows, Vec::<Vec<String>>::new());

    let no_field_rows = assert_multihop_parity(&MultiParityRun {
        program: &program,
        root: no_field_node,
        tree: &tree,
        source: &source,
        base_dict: &frozen,
        kind_words,
        field_words,
        text_kinds: &text_kinds,
        elem_extent: NativeExtent::Own,
        edge_extent: NativeExtent::Own,
        filled_edges: None,
    })
    .expect("no_field ok");
    assert_eq!(no_field_rows, vec![vec!["1".to_owned(), "S:".to_owned()]]);
}

const DEFAULT_TEXT_KINDS: [TextCarriage; 7] = [
    TextCarriage::Omitted,
    TextCarriage::Omitted,
    TextCarriage::Omitted,
    TextCarriage::Carries,
    TextCarriage::Carries,
    TextCarriage::Omitted,
    TextCarriage::Carries,
];

fn run_own_parity(
    program: &PreparedProgram,
    root: PlanNodeId,
    tree: &impl TreeReadServicePort,
    source: &[u8],
    base_dict: &FrozenDictionary,
    kind_words: &[CellWord],
    field_words: &[CellWord],
) -> Result<Vec<Vec<String>>, OperatorFault> {
    assert_multihop_parity(&MultiParityRun {
        program,
        root,
        tree,
        source,
        base_dict,
        kind_words,
        field_words,
        text_kinds: &DEFAULT_TEXT_KINDS,
        elem_extent: NativeExtent::Own,
        edge_extent: NativeExtent::Own,
        filled_edges: None,
    })
}

fn build_call_eval_tree(extra_bad_end: Option<u32>) -> impl TreeReadServicePort {
    let mut tree = builder::empty_tree();
    let sink = tree.writer(Count::from(6_usize));
    sink.enter_node(0_u16.into(), u16::MAX.into(), Offset::from(0));
    sink.enter_node(2_u16.into(), 0_u16.into(), Offset::from(0));
    sink.token(3_u16.into(), 0_u16.into(), Offset::from(0), Offset::from(4));
    sink.leave_node(Offset::from(4));
    if let Some(end) = extra_bad_end {
        sink.token(
            3_u16.into(),
            1_u16.into(),
            Offset::from(0),
            Offset::from(end),
        );
    }
    sink.leave_node(Offset::from(4));
    let _done = sink.finished();
    tree
}

#[test]
fn multihop_invalid_span_on_non_anchored_register_and_mixed_extents_preserve_parity() {
    let mut dict = ryo_symbols::factory::new(Off).layer(&FrozenDictionary::default());
    let kv = intern_vocab(&mut dict, &KINDS);
    let fv = intern_vocab(&mut dict, &FIELDS);
    let (kind_words, field_words) = (kv.vocabulary_words(), fv.vocabulary_words());
    let source = b"eval".to_vec();
    let tree = build_call_eval_tree(Some(99));

    let elem_cols = [0_u32, 1, 2, 3, 4].map(ColumnNumber::from);
    let edge_cols = [0_u32, 1, 2, 3, 4].map(ColumnNumber::from);
    let mut plan = OwnedPlan::new(&elem_cols, &edge_cols);
    let base_c = OwnedPlan::base_c();
    let calls = plan.push_kind_filter("call", None);
    let eval_idents = plan.push_kind_filter("ident", Some("eval"));
    let call_kids = plan.add_step(
        select_pair_call(
            "c",
            "e",
            vec![
                sel_item(col_aliased("c", "id"), "call"),
                sel_item(col_aliased("e", "child"), "child"),
            ],
            cmp(
                Comparator::Equal,
                col_aliased("c", "id"),
                col_aliased("e", "parent"),
            ),
            ProbeMark::Unmarked,
        ),
        vec![PlanInput::Node(calls), PlanInput::Node(base_c)],
    );
    let joined = plan.add_step(
        select_pair_call(
            "l",
            "r",
            vec![sel_item(col_aliased("l", "call"), "id")],
            cmp(
                Comparator::Equal,
                col_aliased("l", "child"),
                col_aliased("r", "id"),
            ),
            ProbeMark::Unmarked,
        ),
        vec![PlanInput::Node(call_kids), PlanInput::Node(eval_idents)],
    );

    let program = plan.prepare(&[joined], kind_words, &mut dict);
    assert_prefix_bound(&program, joined);
    let frozen = ryo_symbols::factory::new(Off).freeze(dict);
    let outcome = run_own_parity(
        &program,
        joined,
        &tree,
        &source,
        &frozen,
        kind_words,
        field_words,
    );
    assert!(matches!(outcome, Err(OperatorFault::InvalidSpan)));

    let valid_tree = build_call_eval_tree(None);
    let mixed_rows = assert_multihop_parity(&MultiParityRun {
        program: &program,
        root: joined,
        tree: &valid_tree,
        source: &source,
        base_dict: &frozen,
        kind_words,
        field_words,
        text_kinds: &DEFAULT_TEXT_KINDS,
        elem_extent: NativeExtent::Own,
        edge_extent: NativeExtent::Whole,
        filled_edges: None,
    })
    .expect("mixed extent fallback ok");
    assert_eq!(mixed_rows, vec![vec!["1".to_owned()]]);

    let filled_tbl =
        TestTable::from_rows(&edges_shape(), &[&[1, 2, 0, u64::from(field_words[0]), 11]]);
    let filled_rows = assert_multihop_parity(&MultiParityRun {
        program: &program,
        root: joined,
        tree: &valid_tree,
        source: &source,
        base_dict: &frozen,
        kind_words,
        field_words,
        text_kinds: &DEFAULT_TEXT_KINDS,
        elem_extent: NativeExtent::Own,
        edge_extent: NativeExtent::Filled,
        filled_edges: Some(filled_tbl),
    })
    .expect("filled edges fallback ok");
    assert_eq!(filled_rows, vec![vec!["1".to_owned()]]);
}

#[test]
fn multihop_probed_base_unification_seed_anchor_and_sibling_semijoin_parity() {
    let mut dict = ryo_symbols::factory::new(Off).layer(&FrozenDictionary::default());
    let kv = intern_vocab(&mut dict, &KINDS);
    let fv = intern_vocab(&mut dict, &FIELDS);
    let (kind_words, field_words) = (kv.vocabulary_words(), fv.vocabulary_words());
    let elem_cols = [0_u32, 1, 2, 3, 4].map(ColumnNumber::from);
    let edge_cols = [0_u32, 1, 2, 3, 4].map(ColumnNumber::from);
    let mut plan = OwnedPlan::new(&elem_cols, &edge_cols);
    let (e_base, g_base) = (OwnedPlan::base_e(), OwnedPlan::base_c());
    let edge_eval_cond = and_e(
        and_e(
            cmp(
                Comparator::Equal,
                col_aliased("l", "child"),
                col_aliased("r", "id"),
            ),
            cmp(
                Comparator::Equal,
                col_aliased("r", "kind"),
                lit_str("ident"),
            ),
        ),
        cmp(Comparator::Equal, col_aliased("r", "text"), lit_str("eval")),
    );
    let edge_eval = plan.add_step(
        select_pair_call(
            "l",
            "r",
            vec![
                sel_item(col_aliased("l", "parent"), "parent"),
                sel_item(col_aliased("l", "child"), "child"),
                sel_item(col_aliased("l", "ordinal"), "ordinal"),
            ],
            edge_eval_cond,
            ProbeMark::Probed(1.into()),
        ),
        vec![PlanInput::Node(g_base), PlanInput::Node(e_base)],
    );
    let sib_cond = and_e(
        cmp(
            Comparator::Equal,
            col_aliased("l", "parent"),
            col_aliased("r", "parent"),
        ),
        cmp(
            Comparator::Greater,
            col_aliased("r", "ordinal"),
            col_aliased("l", "ordinal"),
        ),
    );
    let has_later_sib = plan.add_step(
        select_pair_call(
            "l",
            "r",
            vec![
                sel_item(col_aliased("l", "parent"), "parent"),
                sel_item(col_aliased("l", "child"), "child"),
            ],
            sib_cond,
            ProbeMark::Probed(1.into()),
        ),
        vec![PlanInput::Node(edge_eval), PlanInput::Node(g_base)],
    );

    let program = plan.prepare(&[has_later_sib], kind_words, &mut dict);
    let tree = build_two_ident_call_tree(7);
    assert!(
        builder::prefix(Off, &tree).compiled_node_count(&program) >= Count::from(2_usize),
        "expected both probed Base unification and sibling semijoin to compile"
    );
    let frozen = ryo_symbols::factory::new(Off).freeze(dict);
    let run = |src: &[u8], tr: &_| {
        run_own_parity(
            &program,
            has_later_sib,
            tr,
            src,
            &frozen,
            kind_words,
            field_words,
        )
    };
    assert_eq!(
        run(b"eval ok", &tree).expect("matched"),
        vec![vec!["1".to_owned(), "2".to_owned()]]
    );
    assert_eq!(
        run(b"noop ok", &tree).expect("empty"),
        Vec::<Vec<String>>::new()
    );
    assert!(matches!(
        run(b"eval ok", &build_two_ident_call_tree(999)),
        Err(OperatorFault::InvalidSpan)
    ));
}

#[test]
fn multihop_unfiltered_direct_elements_text_partner_preserves_invalid_span() {
    let mut dict = ryo_symbols::factory::new(Off).layer(&FrozenDictionary::default());
    let kv = intern_vocab(&mut dict, &KINDS);
    let fv = intern_vocab(&mut dict, &FIELDS);
    let (kind_words, field_words) = (kv.vocabulary_words(), fv.vocabulary_words());
    let elem_cols = [0_u32, 1, 2, 3, 4].map(ColumnNumber::from);
    let edge_cols = [0_u32, 1, 2, 3, 4].map(ColumnNumber::from);
    let mut plan = OwnedPlan::new(&elem_cols, &edge_cols);
    let (e_base, g_base) = (OwnedPlan::base_e(), OwnedPlan::base_c());
    let calls = plan.push_kind_filter("call", None);
    let call_kids = plan.add_step(
        select_pair_call(
            "c",
            "e",
            vec![
                sel_item(col_aliased("c", "id"), "call"),
                sel_item(col_aliased("e", "child"), "child"),
            ],
            cmp(
                Comparator::Equal,
                col_aliased("c", "id"),
                col_aliased("e", "parent"),
            ),
            ProbeMark::Unmarked,
        ),
        vec![PlanInput::Node(calls), PlanInput::Node(g_base)],
    );
    // Partner is unfiltered `Base(Elements)` projecting `text` with no kind constraint on `r`.
    let with_text = plan.add_step(
        select_pair_call(
            "l",
            "r",
            vec![
                sel_item(col_aliased("l", "call"), "call"),
                sel_item(col_aliased("r", "text"), "text"),
            ],
            cmp(
                Comparator::Equal,
                col_aliased("l", "child"),
                col_aliased("r", "id"),
            ),
            ProbeMark::Unmarked,
        ),
        vec![PlanInput::Node(call_kids), PlanInput::Node(e_base)],
    );

    let program = plan.prepare(&[with_text], kind_words, &mut dict);
    assert!(
        program
            .as_ref()
            .prefix
            .node_to_binding
            .get(NodeAddress::from(with_text).0)
            .and_then(Option::as_ref)
            .is_some(),
        "expected unfiltered direct text partner root to be prefix-bound"
    );
    let frozen = ryo_symbols::factory::new(Off).freeze(dict);
    let bad_outcome = run_own_parity(
        &program,
        with_text,
        &build_call_eval_tree(Some(99)),
        b"eval",
        &frozen,
        kind_words,
        field_words,
    );
    assert!(matches!(bad_outcome, Err(OperatorFault::InvalidSpan)));

    let ok_rows = run_own_parity(
        &program,
        with_text,
        &build_call_eval_tree(None),
        b"eval",
        &frozen,
        kind_words,
        field_words,
    )
    .expect("valid direct text partner ok");
    assert_eq!(ok_rows, vec![vec!["1".to_owned(), "S:eval".to_owned()]]);
}

fn build_axis_oob_call_tree() -> impl TreeReadServicePort {
    let mut tree = builder::empty_tree();
    let sink = tree.writer(Count::from(6_usize));
    sink.enter_node(0_u16.into(), u16::MAX.into(), Offset::from(0));
    sink.token(3_u16.into(), 0_u16.into(), Offset::from(0), Offset::from(1));
    sink.token(4_u16.into(), 1_u16.into(), Offset::from(2), Offset::from(9));
    sink.token(
        2_u16.into(),
        2_u16.into(),
        Offset::from(10),
        Offset::from(14),
    );
    sink.token(
        2_u16.into(),
        3_u16.into(),
        Offset::from(10),
        Offset::from(999),
    );
    sink.leave_node(Offset::from(14));
    let _done = sink.finished();
    tree
}

#[test]
fn multihop_axis_domain_and_antijoin_rhs_under_later_filter_preserve_invalid_span() {
    let mut dict = ryo_symbols::factory::new(Off).layer(&FrozenDictionary::default());
    let kv = intern_vocab(&mut dict, &KINDS);
    let fv = intern_vocab(&mut dict, &FIELDS);
    let (kind_words, field_words) = (kv.vocabulary_words(), fv.vocabulary_words());
    let elem_cols = [0_u32, 1, 2, 3, 4].map(ColumnNumber::from);
    let edge_cols = [0_u32, 1, 2, 3, 4].map(ColumnNumber::from);
    let mut plan = OwnedPlan::new(&elem_cols, &edge_cols);
    let g_base = OwnedPlan::base_c();
    let idents = plan.push_kind_filter("ident", None);
    let eval_calls = plan.push_kind_filter("call", Some("eval"));
    let axis_node = plan.add_step(
        OperatorCall::Axis(AxisArguments {
            from: 0.into(),
            relation: 1.into(),
            direction: Direction::Ancestor,
            domain: 2.into(),
            exists: ExistsMark::Unmarked,
        }),
        vec![
            PlanInput::Node(idents),
            PlanInput::Node(g_base),
            PlanInput::Node(eval_calls),
        ],
    );
    let filter_nomatch = |pl: &mut OwnedPlan<'_>, src: PlanNodeId| {
        pl.add_step(
            OperatorCall::Select(SelectArguments {
                sources: vec![SelectSource {
                    step: 0.into(),
                    alias: SourceAlias::Written("s".to_owned().into()),
                }],
                columns: listed(vec![sel_item(col_aliased("s", "id"), "id")]),
                condition: RowCondition::Tested(
                    cmp(
                        Comparator::Equal,
                        col_aliased("s", "text"),
                        lit_str("nomatch"),
                    )
                    .into(),
                ),
                probe: ProbeMark::Unmarked,
                count: CountMark::Unmarked,
            }),
            vec![PlanInput::Node(src)],
        )
    };
    let filtered_axis = filter_nomatch(&mut plan, axis_node);
    let antijoin_node = plan.add_step(
        OperatorCall::Antijoin(AntijoinArguments {
            left: 0.into(),
            right: 1.into(),
            left_on: vec![ColumnName::from(String::from("id"))],
            right_on: vec![ColumnName::from(String::from("id"))],
        }),
        vec![PlanInput::Node(idents), PlanInput::Node(eval_calls)],
    );
    let filtered_antijoin = filter_nomatch(&mut plan, antijoin_node);

    let program = plan.prepare(&[filtered_axis, filtered_antijoin], kind_words, &mut dict);
    for root in [filtered_axis, filtered_antijoin] {
        assert!(
            program
                .as_ref()
                .prefix
                .node_to_binding
                .get(NodeAddress::from(root).0)
                .and_then(Option::as_ref)
                .is_some(),
            "expected filtered axis/antijoin root to be prefix-bound"
        );
    }
    let frozen = ryo_symbols::factory::new(Off).freeze(dict);
    let tree = build_axis_oob_call_tree();
    let call_carries = [
        TextCarriage::Omitted,
        TextCarriage::Omitted,
        TextCarriage::Carries,
        TextCarriage::Carries,
        TextCarriage::Carries,
        TextCarriage::Omitted,
        TextCarriage::Carries,
    ];
    for root in [filtered_axis, filtered_antijoin] {
        let outcome = assert_multihop_parity(&MultiParityRun {
            program: &program,
            root,
            tree: &tree,
            source: b"x nomatch eval",
            base_dict: &frozen,
            kind_words,
            field_words,
            text_kinds: &call_carries,
            elem_extent: NativeExtent::Own,
            edge_extent: NativeExtent::Own,
            filled_edges: None,
        });
        assert!(matches!(outcome, Err(OperatorFault::InvalidSpan)));
    }
}

fn assert_prefix_bound(program: &PreparedProgram, root: PlanNodeId) {
    assert!(
        program
            .as_ref()
            .prefix
            .node_to_binding
            .get(NodeAddress::from(root).0)
            .and_then(Option::as_ref)
            .is_some(),
        "expected regression root to be prefix-bound"
    );
}

fn assert_bound_and_call_oob_invalid_span(
    program: &PreparedProgram,
    root: PlanNodeId,
    frozen: &FrozenDictionary,
    kind_words: &[CellWord],
    field_words: &[CellWord],
) {
    assert_prefix_bound(program, root);
    let tree = build_axis_oob_call_tree();
    let call_carries = [
        TextCarriage::Omitted,
        TextCarriage::Omitted,
        TextCarriage::Carries,
        TextCarriage::Carries,
        TextCarriage::Carries,
        TextCarriage::Omitted,
        TextCarriage::Carries,
    ];
    let outcome = assert_multihop_parity(&MultiParityRun {
        program,
        root,
        tree: &tree,
        source: b"x nomatch eval",
        base_dict: frozen,
        kind_words,
        field_words,
        text_kinds: &call_carries,
        elem_extent: NativeExtent::Own,
        edge_extent: NativeExtent::Own,
        filled_edges: None,
    });
    assert!(matches!(outcome, Err(OperatorFault::InvalidSpan)));
}

#[test]
fn multihop_probed_kept_filter_preserves_rhs_invalid_span() {
    let mut dict = ryo_symbols::factory::new(Off).layer(&FrozenDictionary::default());
    let kv = intern_vocab(&mut dict, &KINDS);
    let fv = intern_vocab(&mut dict, &FIELDS);
    let (kind_words, field_words) = (kv.vocabulary_words(), fv.vocabulary_words());
    let elem_cols = [0_u32, 1, 2, 3, 4].map(ColumnNumber::from);
    let edge_cols = [0_u32, 1, 2, 3, 4].map(ColumnNumber::from);
    let mut plan = OwnedPlan::new(&elem_cols, &edge_cols);
    let g_base = OwnedPlan::base_c();
    let idents = plan.push_kind_filter("ident", None);
    let eval_calls = plan.push_kind_filter("call", Some("eval"));
    let call_parents = plan.add_step(
        select_pair_call(
            "e",
            "n",
            vec![sel_item(col_aliased("e", "parent"), "id")],
            and_e(
                cmp(
                    Comparator::Equal,
                    col_aliased("e", "child"),
                    col_aliased("n", "id"),
                ),
                cmp(
                    Comparator::Equal,
                    col_aliased("e", "field"),
                    lit_str("func"),
                ),
            ),
            ProbeMark::Unmarked,
        ),
        vec![PlanInput::Node(g_base), PlanInput::Node(eval_calls)],
    );
    let probed_kept_filter = plan.add_step(
        select_pair_call(
            "k",
            "p",
            vec![sel_item(col_aliased("k", "id"), "id")],
            and_e(
                cmp(
                    Comparator::Equal,
                    col_aliased("k", "id"),
                    col_aliased("p", "id"),
                ),
                cmp(
                    Comparator::Equal,
                    col_aliased("k", "text"),
                    lit_str("nomatch"),
                ),
            ),
            ProbeMark::Probed(1.into()),
        ),
        vec![PlanInput::Node(idents), PlanInput::Node(call_parents)],
    );
    let program = plan.prepare(&[probed_kept_filter], kind_words, &mut dict);
    let frozen = ryo_symbols::factory::new(Off).freeze(dict);
    assert_bound_and_call_oob_invalid_span(
        &program,
        probed_kept_filter,
        &frozen,
        kind_words,
        field_words,
    );
}

#[test]
fn multihop_probed_narrowing_unification_preserves_kept_invalid_span() {
    let mut dict = ryo_symbols::factory::new(Off).layer(&FrozenDictionary::default());
    let kv = intern_vocab(&mut dict, &KINDS);
    let fv = intern_vocab(&mut dict, &FIELDS);
    let (kind_words, field_words) = (kv.vocabulary_words(), fv.vocabulary_words());
    let elem_cols = [0_u32, 1, 2, 3, 4].map(ColumnNumber::from);
    let edge_cols = [0_u32, 1, 2, 3, 4].map(ColumnNumber::from);
    let mut plan = OwnedPlan::new(&elem_cols, &edge_cols);
    let e_base = OwnedPlan::base_e();
    let idents = plan.push_kind_filter("ident", None);
    let ident_or_call = plan.add_step(
        OperatorCall::Select(SelectArguments {
            sources: vec![SelectSource {
                step: 0.into(),
                alias: SourceAlias::Written("e".to_owned().into()),
            }],
            columns: listed(vec![
                sel_item(col_aliased("e", "id"), "id"),
                sel_item(col_aliased("e", "text"), "text"),
            ]),
            condition: RowCondition::Tested(
                or_e(
                    cmp(
                        Comparator::Equal,
                        col_aliased("e", "kind"),
                        lit_str("ident"),
                    ),
                    cmp(Comparator::Equal, col_aliased("e", "kind"), lit_str("call")),
                )
                .into(),
            ),
            probe: ProbeMark::Unmarked,
            count: CountMark::Unmarked,
        }),
        vec![PlanInput::Node(e_base)],
    );
    let probed_narrowed = plan.add_step(
        select_pair_call(
            "k",
            "p",
            vec![
                sel_item(col_aliased("k", "id"), "id"),
                sel_item(col_aliased("k", "text"), "text"),
            ],
            cmp(
                Comparator::Equal,
                col_aliased("k", "id"),
                col_aliased("p", "id"),
            ),
            ProbeMark::Probed(1.into()),
        ),
        vec![PlanInput::Node(ident_or_call), PlanInput::Node(idents)],
    );
    let program = plan.prepare(&[probed_narrowed], kind_words, &mut dict);
    let frozen = ryo_symbols::factory::new(Off).freeze(dict);
    assert_bound_and_call_oob_invalid_span(
        &program,
        probed_narrowed,
        &frozen,
        kind_words,
        field_words,
    );
}

#[test]
fn multihop_probed_heavy_kept_light_probed_swapped_order_preserves_invalid_span() {
    let mut dict = ryo_symbols::factory::new(Off).layer(&FrozenDictionary::default());
    let kv = intern_vocab(&mut dict, &KINDS);
    let fv = intern_vocab(&mut dict, &FIELDS);
    let (kind_words, field_words) = (kv.vocabulary_words(), fv.vocabulary_words());
    let elem_cols = [0_u32, 1, 2, 3, 4].map(ColumnNumber::from);
    let edge_cols = [0_u32, 1, 2, 3, 4].map(ColumnNumber::from);
    let mut plan = OwnedPlan::new(&elem_cols, &edge_cols);
    let g_base = OwnedPlan::base_c();
    let idents = plan.push_kind_filter("ident", None);
    let blocks = plan.push_kind_filter("block", None);
    let heavy_axis = plan.add_step(
        OperatorCall::Axis(AxisArguments {
            from: 0.into(),
            relation: 1.into(),
            direction: Direction::Ancestor,
            domain: 2.into(),
            exists: ExistsMark::Unmarked,
        }),
        vec![
            PlanInput::Node(idents),
            PlanInput::Node(g_base),
            PlanInput::Node(blocks),
        ],
    );
    let eval_calls = plan.push_kind_filter("call", Some("eval"));
    let call_parents = plan.add_step(
        select_pair_call(
            "e",
            "n",
            vec![sel_item(col_aliased("e", "parent"), "id")],
            and_e(
                cmp(
                    Comparator::Equal,
                    col_aliased("e", "child"),
                    col_aliased("n", "id"),
                ),
                cmp(
                    Comparator::Equal,
                    col_aliased("e", "field"),
                    lit_str("func"),
                ),
            ),
            ProbeMark::Unmarked,
        ),
        vec![PlanInput::Node(g_base), PlanInput::Node(eval_calls)],
    );
    let root = plan.add_step(
        select_pair_call(
            "k",
            "p",
            vec![sel_item(col_aliased("k", "id"), "id")],
            cmp(
                Comparator::Equal,
                col_aliased("k", "id"),
                col_aliased("p", "id"),
            ),
            ProbeMark::Probed(1.into()),
        ),
        vec![PlanInput::Node(heavy_axis), PlanInput::Node(call_parents)],
    );
    let program = plan.prepare(&[root], kind_words, &mut dict);
    assert_prefix_bound(&program, root);
    let frozen = ryo_symbols::factory::new(Off).freeze(dict);

    // Tree has `ident` and `block` as siblings (so the stop policy does not short-circuit, yet
    // `heavy_axis` produces 0 rows) plus a `call` with OOB span (light probed faults first!).
    let mut tree = builder::empty_tree();
    let sink = tree.writer(Count::from(6_usize));
    sink.enter_node(0_u16.into(), u16::MAX.into(), Offset::from(0));
    sink.token(3_u16.into(), 0_u16.into(), Offset::from(0), Offset::from(1));
    sink.token(1_u16.into(), 1_u16.into(), Offset::from(2), Offset::from(6));
    sink.token(
        2_u16.into(),
        0_u16.into(),
        Offset::from(2),
        Offset::from(999),
    );
    sink.leave_node(Offset::from(6));
    let _done = sink.finished();
    let outcome = assert_multihop_parity(&MultiParityRun {
        program: &program,
        root,
        tree: &tree,
        source: b"x eval",
        base_dict: &frozen,
        kind_words,
        field_words,
        text_kinds: &[
            TextCarriage::Omitted,
            TextCarriage::Omitted,
            TextCarriage::Carries,
            TextCarriage::Carries,
            TextCarriage::Carries,
            TextCarriage::Omitted,
            TextCarriage::Carries,
        ],
        elem_extent: NativeExtent::Own,
        edge_extent: NativeExtent::Own,
        filled_edges: None,
    });
    assert!(matches!(outcome, Err(OperatorFault::InvalidSpan)));
}

/// Run `assert_multihop_parity` across both `Own` and `Whole` extents for every root in `roots`.
fn run_c3d_parity_trials(
    program: &PreparedProgram,
    roots: &[PlanNodeId],
    frozen: &FrozenDictionary,
    kind_words: &[CellWord],
    field_words: &[CellWord],
    seed: u64,
    trials: usize,
) {
    let text_kinds = [
        TextCarriage::Omitted,
        TextCarriage::Omitted,
        TextCarriage::Carries,
        TextCarriage::Carries,
        TextCarriage::Carries,
        TextCarriage::Omitted,
        TextCarriage::Carries,
    ];
    let mut rng = Rng(seed);
    for trial in 0_usize..trials {
        let (tree, source) = build_multihop_tree(&mut rng, trial % 3_usize == 0_usize);
        for &root in roots {
            for extent in [NativeExtent::Own, NativeExtent::Whole] {
                let _rows = assert_multihop_parity(&MultiParityRun {
                    program,
                    root,
                    tree: &tree,
                    source: &source,
                    base_dict: frozen,
                    kind_words,
                    field_words,
                    text_kinds: &text_kinds,
                    elem_extent: extent,
                    edge_extent: extent,
                    filled_edges: None,
                });
            }
        }
    }
}

/// Project named columns on `plan`.
fn project_named(plan: &mut OwnedPlan<'_>, src: PlanNodeId, cols: &[&str]) -> PlanNodeId {
    plan.add_step(
        OperatorCall::Project(ProjectArguments {
            from: 0.into(),
            columns: cols
                .iter()
                .map(|name| ColumnName::from((*name).to_owned()))
                .collect(),
        }),
        vec![PlanInput::Node(src)],
    )
}

/// Extend `src` on `plan` with constant `(name, value)` pairs.
fn extend_vals(
    plan: &mut OwnedPlan<'_>,
    src: PlanNodeId,
    pairs: Vec<(&str, PlanConstant)>,
) -> PlanNodeId {
    plan.add_step(
        OperatorCall::Extend(ExtendArguments {
            from: 0.into(),
            values: pairs
                .into_iter()
                .map(|(name, value)| ExtendedValue {
                    name: ColumnName::from(name.to_owned()),
                    value,
                })
                .collect(),
        }),
        vec![PlanInput::Node(src)],
    )
}

/// Filter `src` where `cnt == lit` and project `id`.
fn filter_cnt_eq(plan: &mut OwnedPlan<'_>, src: PlanNodeId, lit: i64) -> PlanNodeId {
    plan.add_step(
        OperatorCall::Select(SelectArguments {
            sources: vec![SelectSource {
                step: 0.into(),
                alias: SourceAlias::Unwritten,
            }],
            columns: listed(vec![sel_item(col_unaliased("id"), "id")]),
            condition: RowCondition::Tested(
                cmp(
                    Comparator::Equal,
                    col_unaliased("cnt"),
                    PlanExpression::Literal(PlanConstant::Number(PlanNumber::Whole(lit.into()))),
                )
                .into(),
            ),
            probe: ProbeMark::Unmarked,
            count: CountMark::Unmarked,
        }),
        vec![PlanInput::Node(src)],
    )
}

#[test]
fn wave_c3d_extend_and_union_parity() {
    let elem_cols = [0_u32, 1, 2, 3, 4].map(ColumnNumber::from);
    let edge_cols = [0_u32, 1, 2, 3, 4].map(ColumnNumber::from);
    let mut plan = OwnedPlan::new(&elem_cols, &edge_cols);
    let calls = plan.push_kind_filter("call", None);
    let idents = plan.push_kind_filter("ident", Some("eval"));
    let text = |raw: &str| PlanConstant::Text(LiteralText::from(raw.to_owned()));
    let num = |val: i64| PlanConstant::Number(PlanNumber::Whole(val.into()));
    let ext_calls = extend_vals(
        &mut plan,
        calls,
        vec![
            ("tag", text("brand_new_sym")),
            ("flag", text("true")),
            ("num", num(42_i64)),
        ],
    );
    let b1 = project_named(&mut plan, ext_calls, &["id", "tag"]);
    let ext_idents = extend_vals(&mut plan, idents, vec![("tag", text("brand_new_sym"))]);
    let b2 = project_named(&mut plan, ext_idents, &["tag", "id"]);
    let union_node = plan.add_step(
        OperatorCall::Union(UnionArguments {
            left: 0.into(),
            right: 1.into(),
            extra: vec![],
        }),
        vec![PlanInput::Node(b1), PlanInput::Node(b2)],
    );
    let ext_union = extend_vals(&mut plan, union_node, vec![("extra", num(9_i64))]);
    let all_blocks_or_calls = plan.add_step(
        OperatorCall::Select(SelectArguments {
            sources: vec![SelectSource {
                step: 0.into(),
                alias: SourceAlias::Unwritten,
            }],
            columns: listed(vec![sel_item(col_unaliased("id"), "id")]),
            condition: RowCondition::Tested(
                or_e(
                    cmp(Comparator::Equal, col_unaliased("kind"), lit_str("block")),
                    cmp(Comparator::Equal, col_unaliased("kind"), lit_str("call")),
                )
                .into(),
            ),
            probe: ProbeMark::Unmarked,
            count: CountMark::Unmarked,
        }),
        vec![PlanInput::Node(OwnedPlan::base_e())],
    );
    let anti_union = plan.add_step(
        OperatorCall::Antijoin(AntijoinArguments {
            left: 0.into(),
            right: 1.into(),
            left_on: vec![ColumnName::from(String::from("id"))],
            right_on: vec![ColumnName::from(String::from("id"))],
        }),
        vec![
            PlanInput::Node(all_blocks_or_calls),
            PlanInput::Node(union_node),
        ],
    );
    let mut dict = ryo_symbols::factory::new(Off).layer(&FrozenDictionary::default());
    let kv = intern_vocab(&mut dict, &KINDS);
    let fv = intern_vocab(&mut dict, &FIELDS);
    let (kind_words, field_words) = (kv.vocabulary_words(), fv.vocabulary_words());
    let program = plan.prepare(&[ext_calls, ext_union, anti_union], kind_words, &mut dict);
    assert_prefix_bound(&program, ext_calls);
    assert_prefix_bound(&program, union_node);
    assert_prefix_bound(&program, ext_union);
    assert_prefix_bound(&program, anti_union);
    let frozen = ryo_symbols::factory::new(Off).freeze(dict);
    run_c3d_parity_trials(
        &program,
        &[ext_calls, ext_union, anti_union],
        &frozen,
        kind_words,
        field_words,
        0xC3D1_0001_u64,
        20_usize,
    );
}

#[test]
fn wave_c3d_child_count_group_count_parity() {
    let elem_cols = [0_u32, 1, 2, 3, 4].map(ColumnNumber::from);
    let edge_cols = [0_u32, 1, 2, 3, 4].map(ColumnNumber::from);
    let mut plan = OwnedPlan::new(&elem_cols, &edge_cols);
    let arg_edges = plan.add_step(
        OperatorCall::Select(SelectArguments {
            sources: vec![SelectSource {
                step: 0.into(),
                alias: SourceAlias::Written("e".to_owned().into()),
            }],
            columns: listed(vec![
                sel_item(col_aliased("e", "parent"), "parent"),
                sel_item(col_aliased("e", "child"), "child"),
            ]),
            condition: RowCondition::Tested(
                cmp(Comparator::Equal, col_aliased("e", "field"), lit_str("arg")).into(),
            ),
            probe: ProbeMark::Unmarked,
            count: CountMark::Unmarked,
        }),
        vec![PlanInput::Node(OwnedPlan::base_c())],
    );
    let counts = plan.add_step(
        OperatorCall::GroupCount(GroupCountArguments {
            from: 0.into(),
            keys: vec![ColumnName::from(String::from("parent"))],
            count: ColumnName::from(String::from("cnt")),
            distinct: CountedRows::Distinct(ColumnName::from(String::from("child"))),
        }),
        vec![PlanInput::Node(arg_edges)],
    );
    let calls = plan.push_kind_filter("call", None);
    let call_with_cnt = plan.add_step(
        select_pair_call(
            "c",
            "g",
            vec![
                sel_item(col_aliased("c", "id"), "id"),
                sel_item(col_aliased("g", "cnt"), "cnt"),
            ],
            cmp(
                Comparator::Equal,
                col_aliased("c", "id"),
                col_aliased("g", "parent"),
            ),
            ProbeMark::Unmarked,
        ),
        vec![PlanInput::Node(calls), PlanInput::Node(counts)],
    );
    let cnt_eq_1 = filter_cnt_eq(&mut plan, call_with_cnt, 1_i64);
    let cnt_eq_0 = filter_cnt_eq(&mut plan, call_with_cnt, 0_i64);
    let mut dict = ryo_symbols::factory::new(Off).layer(&FrozenDictionary::default());
    let kv = intern_vocab(&mut dict, &KINDS);
    let fv = intern_vocab(&mut dict, &FIELDS);
    let (kind_words, field_words) = (kv.vocabulary_words(), fv.vocabulary_words());
    let program = plan.prepare(&[call_with_cnt, cnt_eq_1, cnt_eq_0], kind_words, &mut dict);
    assert_prefix_bound(&program, call_with_cnt);
    assert_prefix_bound(&program, cnt_eq_1);
    assert_prefix_bound(&program, cnt_eq_0);
    let frozen = ryo_symbols::factory::new(Off).freeze(dict);
    run_c3d_parity_trials(
        &program,
        &[call_with_cnt, cnt_eq_1, cnt_eq_0],
        &frozen,
        kind_words,
        field_words,
        0xC3D2_0002_u64,
        20_usize,
    );
}

#[test]
fn wave_c3d_six_reg_chain_and_source_matches_parity() {
    let elem_cols = [0_u32, 1, 2, 3, 4].map(ColumnNumber::from);
    let edge_cols = [0_u32, 1, 2, 3, 4].map(ColumnNumber::from);
    let mut plan = OwnedPlan::new(&elem_cols, &edge_cols);
    let g_base = OwnedPlan::base_c();
    let leaf = plan.push_kind_filter("ident", None);
    let mut cur = plan.add_step(
        select_pair_call(
            "n",
            "e",
            vec![
                sel_item(col_aliased("n", "id"), "r0"),
                sel_item(col_aliased("e", "parent"), "r_top"),
            ],
            cmp(
                Comparator::Equal,
                col_aliased("n", "id"),
                col_aliased("e", "child"),
            ),
            ProbeMark::Unmarked,
        ),
        vec![PlanInput::Node(leaf), PlanInput::Node(g_base)],
    );
    for _hop in 0_usize..4_usize {
        cur = plan.add_step(
            select_pair_call(
                "l",
                "e",
                vec![
                    sel_item(col_aliased("l", "r0"), "r0"),
                    sel_item(col_aliased("e", "parent"), "r_top"),
                ],
                cmp(
                    Comparator::Equal,
                    col_aliased("l", "r_top"),
                    col_aliased("e", "child"),
                ),
                ProbeMark::Unmarked,
            ),
            vec![PlanInput::Node(cur), PlanInput::Node(g_base)],
        );
    }
    let idents = plan.push_kind_filter("ident", None);
    let sm = plan.add_step(
        OperatorCall::SourceMatches(SourceMatchesArguments {
            from: 0.into(),
            span: ColumnName::from(String::from("span")),
            base_line: OptionalColumn::Unwritten,
            pattern: LiteralText::from(String::from("eval|alpha")),
            output: ColumnName::from(String::from("mspan")),
            line_output: OptionalColumn::Unwritten,
            capture: OptionalColumn::Unwritten,
            capture_output: OptionalColumn::Unwritten,
            capture_text_output: OptionalColumn::Unwritten,
            capture_line_output: OptionalColumn::Unwritten,
            capture_texts: vec![],
        }),
        vec![PlanInput::Node(idents)],
    );
    let sm_distinct = plan.add_step(
        OperatorCall::Select(SelectArguments {
            sources: vec![SelectSource {
                step: 0.into(),
                alias: SourceAlias::Unwritten,
            }],
            columns: listed(vec![sel_item(col_unaliased("id"), "id")]),
            condition: RowCondition::Every,
            probe: ProbeMark::Unmarked,
            count: CountMark::Unmarked,
        }),
        vec![PlanInput::Node(sm)],
    );
    let mut dict = ryo_symbols::factory::new(Off).layer(&FrozenDictionary::default());
    let kv = intern_vocab(&mut dict, &KINDS);
    let fv = intern_vocab(&mut dict, &FIELDS);
    let (kind_words, field_words) = (kv.vocabulary_words(), fv.vocabulary_words());
    let program = plan.prepare(&[cur, sm_distinct], kind_words, &mut dict);
    assert_prefix_bound(&program, cur);
    assert_prefix_bound(&program, sm_distinct);
    let frozen = ryo_symbols::factory::new(Off).freeze(dict);
    run_c3d_parity_trials(
        &program,
        &[cur, sm_distinct],
        &frozen,
        kind_words,
        field_words,
        0xC3D3_0003_u64,
        10_usize,
    );
}

#[test]
fn wave_c3d_union_and_group_count_preserve_invalid_span_faults() {
    let mut dict = ryo_symbols::factory::new(Off).layer(&FrozenDictionary::default());
    let kv = intern_vocab(&mut dict, &KINDS);
    let fv = intern_vocab(&mut dict, &FIELDS);
    let (kind_words, field_words) = (kv.vocabulary_words(), fv.vocabulary_words());
    let elem_cols = [0_u32, 1, 2, 3, 4].map(ColumnNumber::from);
    let edge_cols = [0_u32, 1, 2, 3, 4].map(ColumnNumber::from);
    let mut plan = OwnedPlan::new(&elem_cols, &edge_cols);
    let g_base = OwnedPlan::base_c();
    let idents = plan.push_kind_filter("ident", Some("x"));
    let calls = plan.push_kind_filter("call", Some("eval"));
    // Union where branch 0 matches cleanly ("ident" = "x") while branch 1 has OOB span ("call" = "eval")!
    let union_fault = plan.add_step(
        OperatorCall::Union(UnionArguments {
            left: 0.into(),
            right: 1.into(),
            extra: vec![],
        }),
        vec![PlanInput::Node(idents), PlanInput::Node(calls)],
    );
    // Child-count GroupCount where child reads text ("call" = "eval") and has OOB span!
    let call_edges = plan.add_step(
        select_pair_call(
            "e",
            "c",
            vec![
                sel_item(col_aliased("e", "parent"), "parent"),
                sel_item(col_aliased("e", "child"), "child"),
            ],
            cmp(
                Comparator::Equal,
                col_aliased("e", "child"),
                col_aliased("c", "id"),
            ),
            ProbeMark::Unmarked,
        ),
        vec![PlanInput::Node(g_base), PlanInput::Node(calls)],
    );
    let gc_fault = plan.add_step(
        OperatorCall::GroupCount(GroupCountArguments {
            from: 0.into(),
            keys: vec![ColumnName::from(String::from("parent"))],
            count: ColumnName::from(String::from("cnt")),
            distinct: CountedRows::Every,
        }),
        vec![PlanInput::Node(call_edges)],
    );
    let roots = plan.push_kind_filter("root", None);
    let block_gc_fault = plan.add_step(
        select_pair_call(
            "b",
            "g",
            vec![
                sel_item(col_aliased("b", "id"), "id"),
                sel_item(col_aliased("g", "cnt"), "cnt"),
            ],
            cmp(
                Comparator::Equal,
                col_aliased("b", "id"),
                col_aliased("g", "parent"),
            ),
            ProbeMark::Unmarked,
        ),
        vec![PlanInput::Node(roots), PlanInput::Node(gc_fault)],
    );
    let program = plan.prepare(&[union_fault, block_gc_fault], kind_words, &mut dict);
    let frozen = ryo_symbols::factory::new(Off).freeze(dict);
    assert_bound_and_call_oob_invalid_span(&program, union_fault, &frozen, kind_words, field_words);
    assert_bound_and_call_oob_invalid_span(
        &program,
        block_gc_fault,
        &frozen,
        kind_words,
        field_words,
    );
}

#[test]
fn wave_c3d_union_single_bag_branch_deduplicates() {
    let mut dict = ryo_symbols::factory::new(Off).layer(&FrozenDictionary::default());
    let kv = intern_vocab(&mut dict, &KINDS);
    let fv = intern_vocab(&mut dict, &FIELDS);
    let (kind_words, field_words) = (kv.vocabulary_words(), fv.vocabulary_words());
    let elem_cols = [0_u32, 1, 2, 3, 4].map(ColumnNumber::from);
    let edge_cols = [0_u32, 1, 2, 3, 4].map(ColumnNumber::from);
    let mut plan = OwnedPlan::new(&elem_cols, &edge_cols);
    let push_bag_kind = |pl: &mut OwnedPlan<'_>, kind_name: &str| {
        let filtered = pl.push_kind_filter(kind_name, None);
        pl.add_step(
            OperatorCall::Project(ProjectArguments {
                from: 0.into(),
                columns: vec![ColumnName::from(String::from("kind"))],
            }),
            vec![PlanInput::Node(filtered)],
        )
    };
    let b0 = push_bag_kind(&mut plan, "ident");
    let b1 = push_bag_kind(&mut plan, "block");
    let union_node = plan.add_step(
        OperatorCall::Union(UnionArguments {
            left: 0.into(),
            right: 1.into(),
            extra: vec![],
        }),
        vec![PlanInput::Node(b0), PlanInput::Node(b1)],
    );
    let program = plan.prepare(&[union_node], kind_words, &mut dict);
    assert_prefix_bound(&program, union_node);
    let frozen = ryo_symbols::factory::new(Off).freeze(dict);
    let tree = build_two_ident_call_tree(7);
    let instruments = Recorder::default();
    let rows = assert_multihop_parity_with_instruments(
        &MultiParityRun {
            program: &program,
            root: union_node,
            tree: &tree,
            source: b"eval ok",
            base_dict: &frozen,
            kind_words,
            field_words,
            text_kinds: &DEFAULT_TEXT_KINDS,
            elem_extent: NativeExtent::Own,
            edge_extent: NativeExtent::Own,
            filled_edges: None,
        },
        instruments.clone(),
    )
    .expect("single-branch union ok");
    let snapshot = instruments
        .snapshot()
        .expect("prefix run closed all scopes");
    let points = &snapshot.threads[&std::thread::current().id()].points;
    assert_eq!(
        points
            .get("ryo_operators::operator_catalog::collections::operators::project::item::project")
            .map(|point| point.calls),
        Some(1)
    );
    assert_eq!(rows, vec![vec!["S:ident".to_owned()]]);
}

fn push_source_matches_step(
    plan: &mut OwnedPlan<'_>,
    src: PlanNodeId,
    span: &str,
    pat: &str,
) -> PlanNodeId {
    plan.add_step(
        OperatorCall::SourceMatches(SourceMatchesArguments {
            from: 0.into(),
            span: ColumnName::from(String::from(span)),
            base_line: OptionalColumn::Unwritten,
            pattern: LiteralText::from(String::from(pat)),
            output: ColumnName::from(String::from("mspan")),
            line_output: OptionalColumn::Unwritten,
            capture: OptionalColumn::Unwritten,
            capture_output: OptionalColumn::Unwritten,
            capture_text_output: OptionalColumn::Unwritten,
            capture_line_output: OptionalColumn::Unwritten,
            capture_texts: vec![],
        }),
        vec![PlanInput::Node(src)],
    )
}

#[test]
fn wave_c3d_stacked_source_matches_different_regs_preserves_invalid_span() {
    let mut dict = ryo_symbols::factory::new(Off).layer(&FrozenDictionary::default());
    let kv = intern_vocab(&mut dict, &KINDS);
    let fv = intern_vocab(&mut dict, &FIELDS);
    let (kind_words, field_words) = (kv.vocabulary_words(), fv.vocabulary_words());
    let elem_cols = [0_u32, 1, 2, 3, 4].map(ColumnNumber::from);
    let edge_cols = [0_u32, 1, 2, 3, 4].map(ColumnNumber::from);
    let mut plan = OwnedPlan::new(&elem_cols, &edge_cols);
    let calls = plan.push_kind_filter("call", None);
    let idents = plan.push_kind_filter("ident", None);
    let call_kids = plan.add_step(
        select_pair_call(
            "c",
            "e",
            vec![
                sel_item(col_aliased("c", "id"), "a_id"),
                sel_item(col_aliased("c", "span"), "a_span"),
                sel_item(col_aliased("e", "child"), "child"),
            ],
            cmp(
                Comparator::Equal,
                col_aliased("c", "id"),
                col_aliased("e", "parent"),
            ),
            ProbeMark::Unmarked,
        ),
        vec![PlanInput::Node(calls), PlanInput::Node(OwnedPlan::base_c())],
    );
    let pair = plan.add_step(
        select_pair_call(
            "l",
            "i",
            vec![
                sel_item(col_aliased("l", "a_id"), "a_id"),
                sel_item(col_aliased("l", "a_span"), "a_span"),
                sel_item(col_aliased("i", "span"), "b_span"),
            ],
            cmp(
                Comparator::Equal,
                col_aliased("l", "child"),
                col_aliased("i", "id"),
            ),
            ProbeMark::Unmarked,
        ),
        vec![PlanInput::Node(call_kids), PlanInput::Node(idents)],
    );
    let push_proj = |pl: &mut OwnedPlan<'_>, src: PlanNodeId, cols: &[&str]| {
        pl.add_step(
            OperatorCall::Select(SelectArguments {
                sources: vec![SelectSource {
                    step: 0.into(),
                    alias: SourceAlias::Unwritten,
                }],
                columns: listed(
                    cols.iter()
                        .map(|name| sel_item(col_unaliased(name), name))
                        .collect(),
                ),
                condition: RowCondition::Every,
                probe: ProbeMark::Unmarked,
                count: CountMark::Unmarked,
            }),
            vec![PlanInput::Node(src)],
        )
    };
    let sm1 = push_source_matches_step(&mut plan, pair, "a_span", "x");
    let sm1_out = push_proj(&mut plan, sm1, &["a_id", "b_span"]);
    let sm2 = push_source_matches_step(&mut plan, sm1_out, "b_span", "never_matches");
    let sm2_out = push_proj(&mut plan, sm2, &["a_id"]);
    let program = plan.prepare(&[sm2_out], kind_words, &mut dict);
    let frozen = ryo_symbols::factory::new(Off).freeze(dict);
    let mut tree = builder::empty_tree();
    let sink = tree.writer(Count::from(4_usize));
    sink.enter_node(0_u16.into(), u16::MAX.into(), Offset::from(0));
    sink.enter_node(2_u16.into(), 0_u16.into(), Offset::from(0));
    sink.token(3_u16.into(), 0_u16.into(), Offset::from(0), Offset::from(4));
    sink.leave_node(Offset::from(999));
    sink.leave_node(Offset::from(999));
    let _done = sink.finished();
    let outcome = run_own_parity(
        &program,
        sm2_out,
        &tree,
        b"eval",
        &frozen,
        kind_words,
        field_words,
    );
    assert!(matches!(
        outcome,
        Err(OperatorFault::InvalidSourceMatchSpan)
    ));
}
