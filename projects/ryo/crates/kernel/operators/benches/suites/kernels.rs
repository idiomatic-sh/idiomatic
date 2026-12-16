//! Price and verify actual relational row kernels.
use crate::builder::{Context, Inputs, Work};
use crate::fixtures::Services;
use crate::fixtures::{CapturedTable, DirectKernel, Invocation, Oracle, select_item};
use crate::tables::{Store, TestTable};
use crate::{builder, fixtures};
use divan::Bencher;
use instrumentation::{Instruments, Off};
use ryo_operators as op;
use ryo_operators::compare::types::Comparator;
use ryo_operators::compare::types::FunctionItems;
use ryo_operators::compare::types::SharedExpression;
use ryo_operators::compare::types::SourceAlias;
use ryo_operators::file_resources::interface::FileResourcesServicePort;
use ryo_operators::kernel_prepare::interface::KernelPrepareServicePort;
use ryo_operators::operands::types::CaptureSeparator;
use ryo_operators::operands::types::CountMark;
use ryo_operators::operands::types::Direction;
use ryo_operators::operands::types::ExistsMark;
use ryo_operators::operands::types::ProbeMark;
use ryo_operators::operands::types::RowCondition;
use ryo_operators::operands::types::SelectedColumns;
use ryo_operators::operands::types::SharedItems;
use ryo_operators::operator_catalog::errors::OperatorFault;
use ryo_operators::operator_catalog::types::AntijoinArguments;
use ryo_operators::operator_catalog::types::AxisArguments;
use ryo_operators::operator_catalog::types::CaptureArguments;
use ryo_operators::operator_catalog::types::OperatorCall;
use ryo_operators::operator_catalog::types::OperatorName;
use ryo_operators::operator_catalog::types::SelectArguments;
use ryo_operators::prepare::concepts::logical_program::interface::LogicalProgramServicePort;
use ryo_operators::prepare::interface::PrepareServicePort;
use ryo_operators::prepare::types::LogicalNode;
use ryo_operators::prepare::types::LogicalProgram;
use ryo_operators::prepare::types::PlanInput;
use ryo_operators::prepare::types::PlanInputList;
use ryo_operators::prepare::types::StepScope;
use ryo_operators::run::interface::RunServicePort;
use ryo_operators::run::types::NativeExtent;
use ryo_operators::run::types::NodeTable;
use ryo_operators::worker_frame::interface::WorkerFrameServicePort as _;
use ryo_replay::{
    Capture, ComponentKit, Counterexample, OperationId, OracleChecks, Preparation, RecordingKit,
    ReplayCase, ReplayError,
};
use ryo_symbols::intern::interface::InternServicePort;
use ryo_symbols::intern::types::Dictionary;
use ryo_symbols::lookup::types::{FrozenDictionary, TextBytes};
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::schema::Shape;
use ryo_tree::tree_read::interface::TreeReadServicePort;
use std::collections::BTreeMap;
use std::marker::PhantomData;

/// Run one complete captured invocation and verify its independent row answer.
pub(crate) struct ProjectReplay;
impl<
    Bind: FnOnce(I, &Tree, Words) -> Services<K, D, G>,
    K: KernelPrepareServicePort + 'static,
    G: LogicalProgramServicePort + 'static,
    D: RunServicePort<Store> + 'static,
    Tree: TreeReadServicePort,
    Words: InternServicePort,
    I: Instruments,
> ReplayCase<I, (I, Words, (Tree, Bind))> for ProjectReplay
{
    const OPERATION: OperationId = OperationId::new("project");
    type Prepared = Work<Tree, Words, D>;
    type Expected = Oracle;
    type Output<'a>
        = Result<NodeTable<TestTable>, OperatorFault>
    where
        Self::Prepared: 'a;
    fn prepare(
        capture: &Capture,
        kit: (I, Words, (Tree, Bind)),
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let (kit, dictionaries, (tree, bind)) = kit;
        let services = bind(kit.clone(), &tree, dictionaries.clone());
        let file_tree = (tree, services);
        fixtures::prepare(
            file_tree,
            dictionaries.clone(),
            capture,
            kit,
            true,
            <Self as ReplayCase<I, (I, Words, (Tree, Bind))>>::OPERATION,
        )
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        builder::execute(state)
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        fixtures::verify(expected, actual, checks);
    }
}

/// Captured inputs for the two-step `Select` replay (1-source filter -> 2-source join + blind dedup).
#[derive(serde::Deserialize)]
struct SelectCaptureInput {
    /// Literal kind filter applied in the first 1-source `Select`.
    kind_filter: i64,
    /// Input node table filtered by the first `Select`.
    nodes: CapturedTable,
    /// Input call table joined by the second `Select`.
    calls: CapturedTable,
}

/// Construct the 1-source filter, 2-source witness-dropping join, and blind-dedup antijoin calls.
fn select_calls(kind_filter: i64) -> [OperatorCall; 3] {
    let step0 = OperatorCall::Select(SelectArguments {
        sources: vec![op::operands::types::SelectSource {
            step: 0.into(),
            alias: SourceAlias::Unwritten,
        }],
        columns: SelectedColumns::Items(SharedItems::from(vec![
            select_item(SourceAlias::Unwritten, "id", "id"),
            select_item(SourceAlias::Unwritten, "file", "file"),
            select_item(SourceAlias::Unwritten, "scope", "scope"),
        ])),
        condition: RowCondition::Tested(SharedExpression::from(fixtures::cmp_expr(
            Comparator::Equal,
            fixtures::col_expr(SourceAlias::Unwritten, "kind"),
            fixtures::whole_expr(kind_filter),
        ))),
        probe: ProbeMark::Unmarked,
        count: CountMark::Unmarked,
    });
    let alias_a = SourceAlias::Written("a".to_owned().into());
    let alias_b = SourceAlias::Written("b".to_owned().into());
    let step1 = OperatorCall::Select(SelectArguments {
        sources: vec![
            op::operands::types::SelectSource {
                step: 0.into(),
                alias: alias_a.clone(),
            },
            op::operands::types::SelectSource {
                step: 1.into(),
                alias: alias_b.clone(),
            },
        ],
        columns: SelectedColumns::Items(SharedItems::from(vec![
            select_item(alias_a.clone(), "scope", "scope"),
            select_item(alias_a.clone(), "file", "file"),
        ])),
        condition: RowCondition::Tested(SharedExpression::from(fixtures::and_expr(
            fixtures::cmp_expr(
                Comparator::Equal,
                fixtures::col_expr(alias_a.clone(), "id"),
                fixtures::col_expr(alias_b.clone(), "caller"),
            ),
            fixtures::cmp_expr(
                Comparator::Equal,
                fixtures::col_expr(alias_a, "file"),
                fixtures::col_expr(alias_b, "file"),
            ),
        ))),
        probe: ProbeMark::Unmarked,
        count: CountMark::Unmarked,
    });
    let step2 = OperatorCall::Antijoin(AntijoinArguments {
        left: 0.into(),
        right: 1.into(),
        left_on: vec!["scope".to_owned().into()],
        right_on: vec!["scope".to_owned().into()],
    });
    [step0, step1, step2]
}

/// Decoded relation inputs shared by execution and stop metadata checks.
pub(crate) struct SelectGraph {
    /// Original node filter.
    kind_filter: i64,
    /// Filter input.
    nodes: (Shape, TestTable),
    /// Join input.
    calls: (Shape, TestTable),
}
impl SelectGraph {
    /// Decode captured tables before measuring any production work.
    pub(crate) fn decode(
        capture: &Capture,
        operation: OperationId,
    ) -> Result<(Self, Oracle), ReplayError> {
        if capture.operation_count(operation)? != 1 {
            return Err(fixtures::err("expected one original select invocation"));
        }
        let input: SelectCaptureInput =
            serde_json::from_slice(capture.file("input.capture")?).map_err(fixtures::err)?;
        let expected = fixtures::validate_oracle(
            serde_json::from_slice(capture.file("expected.capture")?).map_err(fixtures::err)?,
        )?;

        Ok((
            Self {
                kind_filter: input.kind_filter,
                nodes: input.nodes.to_table()?,
                calls: input.calls.to_table()?,
            },
            expected,
        ))
    }
    /// Install the graph including the downstream antijoin that makes the join distinct.
    pub(crate) fn bind<Tree, I, Words, K, D, G>(
        &self,
        file_tree: (Tree, Services<K, D, G>),
        dictionaries: Words,
        kit: I,
        node_source: PlanInput<'_>,
    ) -> Result<Work<Tree, Words, D>, OperatorFault>
    where
        K: KernelPrepareServicePort,
        G: LogicalProgramServicePort,
        D: RunServicePort<Store>,
        Tree: TreeReadServicePort,
        I: Instruments,
        Words: InternServicePort,
    {
        let (nodes_shape, nodes_table) = self.nodes.clone();
        let (calls_shape, calls_table) = self.calls.clone();
        let [step0, step1, step2] = select_calls(self.kind_filter);
        let step0_inputs = [node_source];
        let step1_inputs = [PlanInput::Node(0.into()), PlanInput::Supplied(1.into())];
        let step2_inputs = [node_source, PlanInput::Node(1.into())];
        let builder = &file_tree.1.builder;
        let mut logical = LogicalProgram::default();
        builder.input(&mut logical, node_source, nodes_shape);
        builder.input(&mut logical, PlanInput::Supplied(1.into()), calls_shape);
        let _node0 = builder.node(
            &mut logical,
            LogicalNode {
                call: &step0,
                inputs: PlanInputList(&step0_inputs),
                scope: StepScope::PerFile,
            },
        );
        let node1 = builder.node(
            &mut logical,
            LogicalNode {
                call: &step1,
                inputs: PlanInputList(&step1_inputs),
                scope: StepScope::PerFile,
            },
        );
        let node2 = builder.node(
            &mut logical,
            LogicalNode {
                call: &step2,
                inputs: PlanInputList(&step2_inputs),
                scope: StepScope::PerFile,
            },
        );
        builder.emit(&mut logical, 0_u32.into(), node2, 0_u32.into());
        let mut context = Context {
            dictionaries: dictionaries.clone(),
            rendered: BTreeMap::new(),
            dictionary: dictionaries.layer(&FrozenDictionary::default()),
            bytes: b"fixture text".to_vec(),
        };
        let (
            file_tree,
            Services {
                kernels, worker, ..
            },
        ) = file_tree;
        let prepare = builder::planner(
            kernels,
            dictionaries.clone(),
            builder::relation_catalog(kit.clone()),
            builder::prefix_compiler(dictionaries, kit.clone()),
            kit,
        );
        let plan = PrepareServicePort::prepare(
            &prepare,
            &logical,
            &[],
            FileResourcesServicePort::symbols(&mut context),
        )?;
        let prepared = Work {
            worker,
            plan,
            input: Inputs {
                tables: vec![nodes_table, calls_table],
                hosted: Vec::new(),
                closed: false,
                file: 0.into(),
                fail_next_fill: false,
                tree: file_tree,
                grammar_kinds: TestTable::vocabulary([]),
                grammar_fields: TestTable::vocabulary([]),
                text_policy: Vec::new(),
                extent: NativeExtent::Filled,
            },
            context,
            node: node1,
        };

        Ok(prepared)
    }
}

/// Run a captured 1-source filter feeding a 2-source equality join with blind distinct projection.
pub(crate) struct SelectReplay;
impl<
    Bind: FnOnce(I, &Tree, Words) -> Services<K, D, G>,
    K: KernelPrepareServicePort + 'static,
    G: LogicalProgramServicePort + 'static,
    D: RunServicePort<Store> + 'static,
    Tree: TreeReadServicePort,
    Words: InternServicePort,
    I: Instruments,
> ReplayCase<I, (I, Words, (Tree, Bind))> for SelectReplay
{
    const OPERATION: OperationId = OperationId::new("select");
    type Prepared = Work<Tree, Words, D>;
    type Expected = Oracle;
    type Output<'a>
        = Result<NodeTable<TestTable>, OperatorFault>
    where
        Self::Prepared: 'a;
    fn prepare(
        capture: &Capture,
        kit: (I, Words, (Tree, Bind)),
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let (kit, dictionaries, (tree, bind)) = kit;
        let services = bind(kit.clone(), &tree, dictionaries.clone());
        let file_tree = (tree, services);
        let (input, expected) = SelectGraph::decode(
            capture,
            <Self as ReplayCase<I, (I, Words, (Tree, Bind))>>::OPERATION,
        )?;
        let prepared = input
            .bind(
                file_tree,
                dictionaries.clone(),
                kit,
                PlanInput::Supplied(0.into()),
            )
            .map_err(fixtures::err)?;
        Ok(Preparation { prepared, expected })
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        builder::execute(state)
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        fixtures::verify(expected, actual, checks);
    }
}

/// Captured inputs for the multi-equality `Band` join replay.
#[derive(serde::Deserialize)]
struct BandCaptureInput {
    /// Left interval table (`grp`, `scope`, `lo`, `hi`, `tag`).
    left: CapturedTable,
    /// Right point table (`grp`, `scope`, `pos`, `tag`).
    right: CapturedTable,
}

/// Captured inputs for the tree `Axis` traversal replay.
#[derive(serde::Deserialize)]
struct AxisCaptureInput {
    /// Start nodes (`id`, `file`).
    starts: CapturedTable,
    /// Parent-child edge relation (`parent`, `child`, `file`).
    edges: CapturedTable,
    /// Admitted domain nodes (`id`, `file`).
    domain: CapturedTable,
}

/// Captured inputs for the multi-key skewed `Antijoin` replay.
#[derive(serde::Deserialize)]
struct AntijoinCaptureInput {
    /// Left input table.
    left: CapturedTable,
    /// Right input table.
    right: CapturedTable,
    /// Left join key column names.
    left_on: Vec<String>,
    /// Right join key column names.
    right_on: Vec<String>,
}

/// One input row for the 1-to-many `Capture` replay.
#[derive(serde::Deserialize)]
struct CaptureInputRow {
    /// Node identifier.
    id: u64,
    /// Path string interned as a symbol cell.
    path: String,
    /// File identifier.
    file: u64,
}

/// Captured inputs for the 1-to-many `Capture` replay.
#[derive(serde::Deserialize)]
struct CaptureReplayInput {
    /// Pattern containing `{*...}` and `{...}` capture slots.
    pattern: String,
    /// Separator character set restricting non-crossing slots.
    separator: String,
    /// Ordered capture column names emitted by `Capture`.
    captures: Vec<String>,
    /// Input rows before expansion.
    rows: Vec<CaptureInputRow>,
}

/// One expected expanded row from the 1-to-many `Capture` replay.
#[derive(serde::Deserialize, PartialEq, Eq)]
struct CaptureExpectedRow {
    /// Node identifier.
    id: u64,
    /// Original path text.
    path: String,
    /// File identifier.
    file: u64,
    /// First captured prefix segment.
    prefix: String,
    /// Middle captured segment.
    middle: String,
    /// Final leaf segment.
    leaf: String,
}

/// Independently captured expected output for the 1-to-many `Capture` replay.
#[derive(serde::Deserialize, Eq, PartialEq)]
pub(crate) struct CaptureExpected {
    /// Expected column names in physical order.
    names: Vec<String>,
    /// Expected expanded rows in encounter order.
    rows: Vec<CaptureExpectedRow>,
}

/// Decode the same multi-equality join for both binding and execution replays.
pub(crate) fn band_invocation(
    capture: &Capture,
    operation: OperationId,
) -> Result<Invocation, ReplayError> {
    if capture.operation_count(operation)? != 1 {
        return Err(fixtures::err("expected one original band invocation"));
    }
    let input: BandCaptureInput =
        serde_json::from_slice(capture.file("input.capture")?).map_err(fixtures::err)?;
    let expected = fixtures::validate_oracle(
        serde_json::from_slice(capture.file("expected.capture")?).map_err(fixtures::err)?,
    )?;
    let (left_shape, left_table) = input.left.to_table()?;
    let (right_shape, right_table) = input.right.to_table()?;
    let alias_a = SourceAlias::Written("a".to_owned().into());
    let alias_b = SourceAlias::Written("b".to_owned().into());
    let eq_pred = fixtures::and_expr(
        fixtures::cmp_expr(
            Comparator::Equal,
            fixtures::col_expr(alias_a.clone(), "grp"),
            fixtures::col_expr(alias_b.clone(), "grp"),
        ),
        fixtures::cmp_expr(
            Comparator::Equal,
            fixtures::col_expr(alias_a.clone(), "scope"),
            fixtures::col_expr(alias_b.clone(), "scope"),
        ),
    );
    let range_pred = fixtures::and_expr(
        fixtures::cmp_expr(
            Comparator::GreaterOrEqual,
            fixtures::col_expr(alias_b.clone(), "pos"),
            fixtures::col_expr(alias_a.clone(), "lo"),
        ),
        fixtures::cmp_expr(
            Comparator::LessOrEqual,
            fixtures::col_expr(alias_b.clone(), "pos"),
            fixtures::col_expr(alias_a.clone(), "hi"),
        ),
    );
    let tag_pred = fixtures::and_expr(
        fixtures::cmp_expr(
            Comparator::Greater,
            fixtures::col_expr(alias_a.clone(), "tag"),
            fixtures::whole_expr(0),
        ),
        fixtures::cmp_expr(
            Comparator::Greater,
            fixtures::col_expr(alias_b.clone(), "tag"),
            fixtures::whole_expr(0),
        ),
    );
    let call = OperatorCall::Select(SelectArguments {
        sources: vec![
            op::operands::types::SelectSource {
                step: 0.into(),
                alias: alias_a.clone(),
            },
            op::operands::types::SelectSource {
                step: 1.into(),
                alias: alias_b,
            },
        ],
        columns: SelectedColumns::Items(SharedItems::from(vec![
            select_item(alias_a.clone(), "grp", "grp"),
            select_item(alias_a.clone(), "scope", "scope"),
            select_item(alias_a.clone(), "lo", "lo"),
            select_item(alias_a, "hi", "hi"),
        ])),
        condition: RowCondition::Tested(SharedExpression::from(fixtures::and_expr(
            fixtures::and_expr(eq_pred, range_pred),
            tag_pred,
        ))),
        probe: ProbeMark::Probed(1.into()),
        count: CountMark::Unmarked,
    });

    Ok(Invocation {
        call,
        shapes: vec![left_shape, right_shape],
        tables: vec![left_table, right_table],
        oracle: expected,
    })
}

/// Run a captured multi-equality band join exercising `operators.kernel.select.band`.
pub(crate) struct BandReplay;
impl<
    Bind: FnOnce(I, &Tree, Words) -> Services<K, D, G>,
    K: KernelPrepareServicePort + 'static,
    G: LogicalProgramServicePort + 'static,
    D: RunServicePort<Store> + 'static,
    Tree: TreeReadServicePort,
    Words: InternServicePort,
    I: Instruments,
> ReplayCase<I, (I, Words, (Tree, Bind))> for BandReplay
{
    const OPERATION: OperationId = OperationId::new("band");
    type Prepared = Work<Tree, Words, D>;
    type Expected = Oracle;
    type Output<'a>
        = Result<NodeTable<TestTable>, OperatorFault>
    where
        Self::Prepared: 'a;
    fn prepare(
        capture: &Capture,
        kit: (I, Words, (Tree, Bind)),
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let (kit, dictionaries, (tree, bind)) = kit;
        let services = bind(kit.clone(), &tree, dictionaries.clone());
        let file_tree = (tree, services);
        fixtures::prepare_invocation(
            file_tree,
            dictionaries.clone(),
            band_invocation(
                capture,
                <Self as ReplayCase<I, (I, Words, (Tree, Bind))>>::OPERATION,
            )?,
            kit,
        )
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        builder::execute(state)
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        fixtures::verify(expected, actual, checks);
    }
}

/// Run a captured transitive descendant `Axis` traversal over a multi-depth syntax forest.
pub(crate) struct AxisReplay;
impl<
    Bind: FnOnce(I, &Tree, Words) -> Services<K, D, G>,
    K: KernelPrepareServicePort + 'static,
    G: LogicalProgramServicePort + 'static,
    D: RunServicePort<Store> + 'static,
    Tree: TreeReadServicePort,
    Words: InternServicePort,
    I: Instruments,
> ReplayCase<I, (I, Words, (Tree, Bind))> for AxisReplay
{
    const OPERATION: OperationId = OperationId::new("axis");
    type Prepared = Work<Tree, Words, D>;
    type Expected = Oracle;
    type Output<'a>
        = Result<NodeTable<TestTable>, OperatorFault>
    where
        Self::Prepared: 'a;
    fn prepare(
        capture: &Capture,
        kit: (I, Words, (Tree, Bind)),
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let (kit, dictionaries, (tree, bind)) = kit;
        let services = bind(kit.clone(), &tree, dictionaries.clone());
        let file_tree = (tree, services);
        if capture.operation_count(<Self as ReplayCase<I, (I, Words, (Tree, Bind))>>::OPERATION)?
            != 1
        {
            return Err(fixtures::err("expected one original axis invocation"));
        }
        let input: AxisCaptureInput =
            serde_json::from_slice(capture.file("input.capture")?).map_err(fixtures::err)?;
        let expected = fixtures::validate_oracle(
            serde_json::from_slice(capture.file("expected.capture")?).map_err(fixtures::err)?,
        )?;
        let (starts_shape, starts_table) = input.starts.to_table()?;
        let (edges_shape, edges_table) = input.edges.to_table()?;
        let (domain_shape, domain_table) = input.domain.to_table()?;
        let call = OperatorCall::Axis(AxisArguments {
            from: 0.into(),
            relation: 1.into(),
            direction: Direction::Descendant,
            domain: 2.into(),
            exists: ExistsMark::Unmarked,
        });
        let prepared = fixtures::restore_bound(
            file_tree,
            dictionaries.clone(),
            &call,
            [
                PlanInput::Supplied(0.into()),
                PlanInput::Supplied(1.into()),
                PlanInput::Supplied(2.into()),
            ],
            &[starts_shape, edges_shape, domain_shape],
            vec![starts_table, edges_table, domain_table],
            kit,
        )
        .map_err(fixtures::err)?;
        Ok(Preparation { prepared, expected })
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        builder::execute(state)
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        fixtures::verify(expected, actual, checks);
    }
}

/// Run a captured multi-key `Antijoin` with a heavily skewed first key column.
pub(crate) struct AntijoinReplay;
impl<
    Bind: FnOnce(I, &Tree, Words) -> Services<K, D, G>,
    K: KernelPrepareServicePort + 'static,
    G: LogicalProgramServicePort + 'static,
    D: RunServicePort<Store> + 'static,
    Tree: TreeReadServicePort,
    Words: InternServicePort,
    I: Instruments,
> ReplayCase<I, (I, Words, (Tree, Bind))> for AntijoinReplay
{
    const OPERATION: OperationId = OperationId::new("antijoin");
    type Prepared = Work<Tree, Words, D>;
    type Expected = Oracle;
    type Output<'a>
        = Result<NodeTable<TestTable>, OperatorFault>
    where
        Self::Prepared: 'a;
    fn prepare(
        capture: &Capture,
        kit: (I, Words, (Tree, Bind)),
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let (kit, dictionaries, (tree, bind)) = kit;
        let services = bind(kit.clone(), &tree, dictionaries.clone());
        let file_tree = (tree, services);
        if capture.operation_count(<Self as ReplayCase<I, (I, Words, (Tree, Bind))>>::OPERATION)?
            != 1
        {
            return Err(fixtures::err("expected one original antijoin invocation"));
        }
        let input: AntijoinCaptureInput =
            serde_json::from_slice(capture.file("input.capture")?).map_err(fixtures::err)?;
        let expected = fixtures::validate_oracle(
            serde_json::from_slice(capture.file("expected.capture")?).map_err(fixtures::err)?,
        )?;
        let (left_shape, left_table) = input.left.to_table()?;
        let (right_shape, right_table) = input.right.to_table()?;
        let call = OperatorCall::Antijoin(AntijoinArguments {
            left: 0.into(),
            right: 1.into(),
            left_on: input.left_on.into_iter().map(Into::into).collect(),
            right_on: input.right_on.into_iter().map(Into::into).collect(),
        });
        let prepared = fixtures::restore_bound(
            file_tree,
            dictionaries.clone(),
            &call,
            [PlanInput::Supplied(0.into()), PlanInput::Supplied(1.into())],
            &[left_shape, right_shape],
            vec![left_table, right_table],
            kit,
        )
        .map_err(fixtures::err)?;
        Ok(Preparation { prepared, expected })
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        builder::execute(state)
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        fixtures::verify(expected, actual, checks);
    }
}

/// Decode one interned symbol word from `dictionary` into UTF-8 text.
fn decode_symbol(dictionary: &Dictionary, word: u64) -> Result<String, ReplayError> {
    let id = u32::try_from(word).map_err(fixtures::err)?;
    let bytes: &[u8] = TextBytes::from(&dictionary[id.into()]).into();
    std::str::from_utf8(bytes)
        .map(str::to_owned)
        .map_err(fixtures::err)
}

/// Decode one expanded capture output row into its comparable string/integer record.
fn decode_capture_row(
    row: &[u64],
    dictionary: &Dictionary,
) -> Result<CaptureExpectedRow, ReplayError> {
    let &[id, path_word, file, prefix_word, middle_word, leaf_word] = row else {
        return Err(fixtures::err("unexpected capture output width"));
    };
    Ok(CaptureExpectedRow {
        id,
        path: decode_symbol(dictionary, path_word)?,
        file,
        prefix: decode_symbol(dictionary, prefix_word)?,
        middle: decode_symbol(dictionary, middle_word)?,
        leaf: decode_symbol(dictionary, leaf_word)?,
    })
}

/// Run a captured 1-to-many pattern `Capture` and verify every decoded capture spelling.
pub(crate) struct CaptureReplay;
impl<
    Bind: FnOnce(I, &Tree, Words) -> Services<K, D, G>,
    K: KernelPrepareServicePort + 'static,
    G: LogicalProgramServicePort + 'static,
    D: RunServicePort<Store> + 'static,
    Tree: TreeReadServicePort,
    Words: InternServicePort,
    I: Instruments,
> ReplayCase<I, (I, Words, (Tree, Bind))> for CaptureReplay
{
    const OPERATION: OperationId = OperationId::new("capture");
    type Prepared = Work<Tree, Words, D>;
    type Expected = CaptureExpected;
    type Output<'a>
        = Result<(NodeTable<TestTable>, &'a Dictionary), OperatorFault>
    where
        Self::Prepared: 'a;
    fn prepare(
        capture: &Capture,
        kit: (I, Words, (Tree, Bind)),
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let (kit, dictionaries, (tree, bind)) = kit;
        let services = bind(kit.clone(), &tree, dictionaries.clone());
        let file_tree = (tree, services);
        if capture.operation_count(<Self as ReplayCase<I, (I, Words, (Tree, Bind))>>::OPERATION)?
            != 1
        {
            return Err(fixtures::err("expected one original capture invocation"));
        }
        let input: CaptureReplayInput =
            serde_json::from_slice(capture.file("input.capture")?).map_err(fixtures::err)?;
        let expected: CaptureExpected =
            serde_json::from_slice(capture.file("expected.capture")?).map_err(fixtures::err)?;
        let mut dictionary = dictionaries.layer(&FrozenDictionary::default());
        let shape = Shape::from(vec![
            ryo_table::table::types::ShapeColumn {
                name: "id".to_owned().into(),
                kind: ryo_table::table::types::CellKind::Node,
            },
            ryo_table::table::types::ShapeColumn {
                name: "path".to_owned().into(),
                kind: ryo_table::table::types::CellKind::Symbol,
            },
            ryo_table::table::types::ShapeColumn {
                name: "file".to_owned().into(),
                kind: ryo_table::table::types::CellKind::File,
            },
        ]);
        let mut raw_rows = Vec::with_capacity(input.rows.len());
        for row in &input.rows {
            let symbol = u64::from(u32::from(
                dictionaries.intern(&mut dictionary, row.path.as_bytes().into()),
            ));
            raw_rows.push([row.id, symbol, row.file]);
        }
        let table = TestTable::from_rows(
            &shape,
            &raw_rows
                .iter()
                .map(<[u64; 3]>::as_slice)
                .collect::<Vec<_>>(),
        );
        let separator = if input.separator.is_empty() {
            CaptureSeparator::Unwritten
        } else {
            CaptureSeparator::Written(input.separator.into())
        };
        let call = OperatorCall::Capture(CaptureArguments {
            from: 0.into(),
            path: "path".to_owned().into(),
            pattern: input.pattern.into(),
            captures: input.captures.into_iter().map(Into::into).collect(),
            separator,
        });
        let sources = [PlanInput::Supplied(0.into())];
        let prepared = fixtures::restore_dictionary(
            file_tree,
            dictionaries.clone(),
            &[(&call, &sources)],
            &[shape],
            vec![table],
            kit,
            dictionary,
        )
        .map_err(fixtures::err)?;
        Ok(Preparation { prepared, expected })
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let output = builder::execute(state)?;
        Ok((output, &state.context.dictionary))
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        let Ok((NodeTable::Materialized(table), dictionary)) = actual else {
            checks.check(
                "nonempty-output",
                Err(fixtures::err("capture returned nonempty table")),
            );
            return;
        };
        let check = |holds: bool, label: &str| {
            if holds {
                Ok(())
            } else {
                Err(fixtures::err(label))
            }
        };
        checks.check(
            "logical-row-count",
            check(
                expected.rows.len() == usize::from(table.rows()),
                "row count differs",
            ),
        );
        checks.check(
            "ordered-output-names",
            check(
                table.names().eq(expected.names.iter().map(String::as_str)),
                "output schema differs",
            ),
        );
        let decoded = table
            .rows_as_words()
            .iter()
            .map(|row| decode_capture_row(row, dictionary))
            .collect::<Result<Vec<_>, _>>();
        checks.check(
            "ordered-captured-spellings",
            decoded.and_then(|rows| check(rows == expected.rows, "captured spellings differ")),
        );
    }
}
/// Exercise the operation selected by the catalog through Run with warm file-local storage.
pub(crate) fn measure(bencher: Bencher<'_, '_>, size: u32, kind: OperatorName) {
    let mut work = fixtures::checked(
        crate::test_operations::workload(kind, size, Off),
        "registered kernel binds",
    );
    let check = fixtures::checked(builder::execute(&mut work), "registered kernel executes");
    assert!(
        !matches!(check, NodeTable::Absent),
        "registered kernel produced no result"
    );
    drop(check);
    work.worker.ended();
    let mut wrapped = ryo_operators::run::factory::new(
        ryo_operators::run_driver::factory::new(
            DirectKernel(builder::kernels(ryo_symbols::factory::new(Off), Off)),
            ryo_operators::stops::factory::new(
                builder::evaluation(FunctionItems, &Off),
                builder::prefix(Off, &work.input.tree),
                Off,
            ),
            ryo_operators::run::concepts::evaluate::factory::new(Off),
            Off,
        ),
        Store::<false>::default(),
        Off,
    );
    fixtures::checked(
        wrapped.run(&work.plan, work.node, &mut work.input, &mut work.context),
        "wrapped kernel executes",
    );
    wrapped.ended();
    bencher.bench_local(|| {
        let rows = fixtures::checked(builder::execute(&mut work), "checked kernel executes");
        drop(std::hint::black_box(rows));
        work.worker.ended();
    });
}

impl<Owner: ?Sized> Counterexample<Owner> for CaptureExpected {
    fn change(&mut self) -> Result<(), ReplayError> {
        <Vec<String> as Counterexample<Owner>>::change(&mut self.names)?;
        Ok(())
    }
}

/// Select one production entry in a physical worker workload.
pub(crate) trait PhysicalOperation<T> {
    /// Independently runnable operation.
    const ISOLATED: OperationId;
    /// The named service, or the physical item's own dispatch.
    const POINT: Option<&'static str> = None;
}
/// Select the item called by the worker.
pub(crate) struct Item;

/// Bind each operation to the worker that restores its inputs and verifies its answer.
macro_rules! physical_operation {
    ($scope:ident, $worker:ident, $operation:literal, $point:literal) => {
        #[doc = $operation]
        pub(crate) struct $scope;
        physical_operation!(@bind $scope, $worker, $operation, $point);
    };
    (@bind $scope:ident, $worker:ident, $operation:literal $(, $point:literal)?) => {
        impl PhysicalOperation<$worker> for $scope {
            const ISOLATED: OperationId = OperationId::new($operation);
            $(const POINT: Option<&'static str> = Some($point);)?
        }
    };
}
physical_operation!(@bind Item, BandReplay, "item.select");
physical_operation!(
    SelectionScan,
    BandReplay,
    "kernel.scan-selection",
    "ryo_operators::kernels::concepts::selection_scan::service::scan"
);
physical_operation!(
    SelectionPair,
    BandReplay,
    "kernel.select-pair",
    "ryo_operators::kernels::concepts::selection_paths::service::run_select_pair"
);
physical_operation!(@bind Item, AxisReplay, "item.axis");
physical_operation!(@bind Item, CaptureReplay, "item.capture");
physical_operation!(@bind Item, AntijoinReplay, "item.antijoin");
physical_operation!(
    FirstRows,
    ProjectReplay,
    "run.first-rows",
    "ryo_operators::run::concepts::row_groups::service::first_rows"
);
physical_operation!(
    AxisWalk,
    AxisReplay,
    "kernel.run-filled",
    "ryo_operators::kernels::concepts::axis::service::run_filled"
);
physical_operation!(
    Pair,
    BandReplay,
    "kernel.run-pair",
    "ryo_operators::kernels::concepts::band::service::run_pair"
);
physical_operation!(
    Projection,
    BandReplay,
    "kernel.compile-projections",
    "ryo_operators::kernels::concepts::flat_eval::service::compile_projections"
);

physical_operation!(
    ResolveInput,
    ProjectReplay,
    "run.resolve-input",
    "ryo_operators::run::concepts::inputs::service::resolve_input"
);
physical_operation!(
    Install,
    ProjectReplay,
    "run.install",
    "ryo_operators::run::service::install"
);
/// Run the measured production body below the regular kernel dispatch.
pub(crate) struct IsolatedReplay<T, Scope = Item>(PhantomData<(T, Scope)>);
impl<
    Bind: FnOnce(ComponentKit, &Tree, Words) -> Services<K, D, G>,
    K: KernelPrepareServicePort + 'static,
    G: LogicalProgramServicePort + 'static,
    D: RunServicePort<Store> + 'static,
    Tree: TreeReadServicePort,
    Words: InternServicePort,
    T: ReplayCase<ComponentKit, (ComponentKit, Words, (Tree, Bind))>,
    Scope: PhysicalOperation<T>,
> ReplayCase<RecordingKit, (RecordingKit, Words, (Tree, Bind))> for IsolatedReplay<T, Scope>
where
    T::Expected: Counterexample<Self>,
{
    const OPERATION: OperationId = Scope::ISOLATED;
    type Prepared = T::Prepared;
    type Expected = T::Expected;
    type Output<'a>
        = T::Output<'a>
    where
        Self::Prepared: 'a;
    fn prepare(
        capture: &Capture,
        kit: (RecordingKit, Words, (Tree, Bind)),
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let (kit, dictionaries, (file, bind)) = kit;
        let observer = Scope::POINT.map_or_else(|| kit.component(), |point| kit.at_point(point));
        T::prepare(capture, (observer, dictionaries, (file, bind)))
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        T::run(state)
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        T::verify(expected, actual, checks);
    }
}
