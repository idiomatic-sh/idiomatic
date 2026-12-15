//! Price and verify actual relational row kernels.
use crate::{builder, tables::TestTable};
use instrumentation::{Instruments, Off};
use ryo_operators::{self as op, NodeTable};
use ryo_replay::{Capture, OperationId, OracleChecks, Preparation, ReplayCase, ReplayError};
use ryo_symbols::{intern::types::Dictionary, lookup::types::FrozenDictionary};

/// Run one complete captured invocation and verify its independent row answer.
pub(crate) struct ProjectReplay;
impl<
    Prefix: ryo_operators::prefix::interface::PrefixServicePort + 'static,
    Tree: ryo_tree::tree_read::interface::TreeReadServicePort,
    Words: ryo_symbols::intern::interface::InternServicePort,
    I: Instruments,
> ReplayCase<I, (I, Words, (Tree, Prefix))> for ProjectReplay
{
    const OPERATION: OperationId = OperationId::new("project");
    type Prepared = builder::Work<I, Tree, Words, Prefix>;
    type Expected = crate::fixtures::Oracle;
    type Output<'a>
        = Result<NodeTable<TestTable>, op::OperatorFault>
    where
        Self::Prepared: 'a;
    fn prepare(
        capture: &Capture,
        kit: (I, Words, (Tree, Prefix)),
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let (kit, dictionaries, file_tree) = kit;
        crate::fixtures::prepare(
            file_tree,
            dictionaries.clone(),
            capture,
            kit,
            true,
            <Self as ReplayCase<I, (I, Words, (Tree, Prefix))>>::OPERATION,
        )
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        builder::execute(state)
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        crate::fixtures::verify(expected, actual, checks);
    }
}

use crate::fixtures::{and_expr, cmp_expr, col_expr, select_item, whole_expr};

/// Captured inputs for the two-step `Select` replay (1-source filter -> 2-source join + blind dedup).
#[derive(serde::Deserialize)]
struct SelectCaptureInput {
    /// Literal kind filter applied in the first 1-source `Select`.
    kind_filter: i64,
    /// Input node table filtered by the first `Select`.
    nodes: crate::fixtures::CapturedTable,
    /// Input call table joined by the second `Select`.
    calls: crate::fixtures::CapturedTable,
}

/// Construct the 1-source filter, 2-source witness-dropping join, and blind-dedup antijoin calls.
fn select_calls(kind_filter: i64) -> [op::OperatorCall; 3] {
    let step0 = op::OperatorCall::Select(op::SelectArguments {
        sources: vec![op::SelectSource {
            step: 0.into(),
            alias: op::SourceAlias::Unwritten,
        }],
        columns: op::SelectedColumns::Items(op::SharedItems::from(vec![
            select_item(op::SourceAlias::Unwritten, "id", "id"),
            select_item(op::SourceAlias::Unwritten, "file", "file"),
            select_item(op::SourceAlias::Unwritten, "scope", "scope"),
        ])),
        condition: op::RowCondition::Tested(op::SharedExpression::from(cmp_expr(
            op::Comparator::Equal,
            col_expr(op::SourceAlias::Unwritten, "kind"),
            whole_expr(kind_filter),
        ))),
        probe: op::ProbeMark::Unmarked,
        count: op::CountMark::Unmarked,
    });
    let alias_a = op::SourceAlias::Written("a".to_owned().into());
    let alias_b = op::SourceAlias::Written("b".to_owned().into());
    let step1 = op::OperatorCall::Select(op::SelectArguments {
        sources: vec![
            op::SelectSource {
                step: 0.into(),
                alias: alias_a.clone(),
            },
            op::SelectSource {
                step: 1.into(),
                alias: alias_b.clone(),
            },
        ],
        columns: op::SelectedColumns::Items(op::SharedItems::from(vec![
            select_item(alias_a.clone(), "scope", "scope"),
            select_item(alias_a.clone(), "file", "file"),
        ])),
        condition: op::RowCondition::Tested(op::SharedExpression::from(and_expr(
            cmp_expr(
                op::Comparator::Equal,
                col_expr(alias_a.clone(), "id"),
                col_expr(alias_b.clone(), "caller"),
            ),
            cmp_expr(
                op::Comparator::Equal,
                col_expr(alias_a, "file"),
                col_expr(alias_b, "file"),
            ),
        ))),
        probe: op::ProbeMark::Unmarked,
        count: op::CountMark::Unmarked,
    });
    let step2 = op::OperatorCall::Antijoin(op::AntijoinArguments {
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
    nodes: (ryo_table::table::schema::Shape, TestTable),
    /// Join input.
    calls: (ryo_table::table::schema::Shape, TestTable),
}
impl SelectGraph {
    /// Decode captured tables before measuring any production work.
    pub(crate) fn decode(
        capture: &Capture,
        operation: OperationId,
    ) -> Result<(Self, crate::fixtures::Oracle), ReplayError> {
        if capture.operation_count(operation)? != 1 {
            return Err(crate::fixtures::err(
                "expected one original select invocation",
            ));
        }
        let input: SelectCaptureInput =
            serde_json::from_slice(capture.file("input.capture")?).map_err(crate::fixtures::err)?;
        let expected = crate::fixtures::validate_oracle(
            serde_json::from_slice(capture.file("expected.capture")?)
                .map_err(crate::fixtures::err)?,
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
    pub(crate) fn bind<Tree, I, Words, Prefix>(
        &self,
        file_tree: (Tree, Prefix),
        dictionaries: Words,
        kit: I,
        node_source: op::PlanInput<'_>,
    ) -> Result<builder::Work<I, Tree, Words, Prefix>, op::OperatorFault>
    where
        Prefix: ryo_operators::prefix::interface::PrefixServicePort,
        Tree: ryo_tree::tree_read::interface::TreeReadServicePort,
        I: Instruments,
        Words: ryo_symbols::intern::interface::InternServicePort,
    {
        let (nodes_shape, nodes_table) = self.nodes.clone();
        let (calls_shape, calls_table) = self.calls.clone();
        let [step0, step1, step2] = select_calls(self.kind_filter);
        let step0_inputs = [node_source];
        let step1_inputs = [
            op::PlanInput::Node(0.into()),
            op::PlanInput::Supplied(1.into()),
        ];
        let step2_inputs = [node_source, op::PlanInput::Node(1.into())];
        let mut logical = op::prepare::service::logical_program();
        op::prepare::service::input(&mut logical, node_source, nodes_shape);
        op::prepare::service::input(&mut logical, op::PlanInput::Supplied(1.into()), calls_shape);
        let _node0 = op::prepare::service::node(
            &mut logical,
            op::LogicalNode {
                call: &step0,
                inputs: op::PlanInputList(&step0_inputs),
                scope: op::StepScope::PerFile,
            },
        );
        let node1 = op::prepare::service::node(
            &mut logical,
            op::LogicalNode {
                call: &step1,
                inputs: op::PlanInputList(&step1_inputs),
                scope: op::StepScope::PerFile,
            },
        );
        let node2 = op::prepare::service::node(
            &mut logical,
            op::LogicalNode {
                call: &step2,
                inputs: op::PlanInputList(&step2_inputs),
                scope: op::StepScope::PerFile,
            },
        );
        op::prepare::service::emit(&mut logical, 0_u32.into(), node2, 0_u32.into());
        let mut context = builder::Context {
            dictionaries: dictionaries.clone(),
            rendered: std::collections::BTreeMap::new(),
            dictionary: dictionaries.layer(&FrozenDictionary::default()),
            bytes: b"fixture text".to_vec(),
        };
        let kernels = builder::kernels(dictionaries.clone(), kit.clone());
        let prepare = op::PrepareService::new(kernels.clone(), dictionaries, kit.clone());
        let plan = op::Prepare::prepare(
            &prepare,
            &logical,
            &[],
            op::Resources::symbols(&mut context),
        )?;
        let (file_tree, prefix) = file_tree;
        let stops = op::StopsService::new(op::FunctionItems::all(), prefix, kit.clone());
        let prepared = builder::Work {
            driver: op::RunService::new(kernels, stops, kit),
            plan,
            worker: op::FileBuffers::from(crate::tables::Store::<false>::default()),
            input: builder::Inputs {
                tables: vec![nodes_table, calls_table],
                hosted: Vec::new(),
                closed: false,
                file: 0.into(),
                fail_next_fill: false,
                tree: file_tree,
                grammar_kinds: TestTable::vocabulary([]),
                grammar_fields: TestTable::vocabulary([]),
                text_policy: Vec::new(),
                extent: op::NativeExtent::Filled,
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
    Prefix: ryo_operators::prefix::interface::PrefixServicePort + 'static,
    Tree: ryo_tree::tree_read::interface::TreeReadServicePort,
    Words: ryo_symbols::intern::interface::InternServicePort,
    I: Instruments,
> ReplayCase<I, (I, Words, (Tree, Prefix))> for SelectReplay
{
    const OPERATION: OperationId = OperationId::new("select");
    type Prepared = builder::Work<I, Tree, Words, Prefix>;
    type Expected = crate::fixtures::Oracle;
    type Output<'a>
        = Result<NodeTable<TestTable>, op::OperatorFault>
    where
        Self::Prepared: 'a;
    fn prepare(
        capture: &Capture,
        kit: (I, Words, (Tree, Prefix)),
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let (kit, dictionaries, file_tree) = kit;
        let (input, expected) = SelectGraph::decode(
            capture,
            <Self as ReplayCase<I, (I, Words, (Tree, Prefix))>>::OPERATION,
        )?;
        let prepared = input
            .bind(
                file_tree,
                dictionaries.clone(),
                kit,
                op::PlanInput::Supplied(0.into()),
            )
            .map_err(crate::fixtures::err)?;
        Ok(Preparation { prepared, expected })
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        builder::execute(state)
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        crate::fixtures::verify(expected, actual, checks);
    }
}

/// Captured inputs for the multi-equality `Band` join replay.
#[derive(serde::Deserialize)]
struct BandCaptureInput {
    /// Left interval table (`grp`, `scope`, `lo`, `hi`, `tag`).
    left: crate::fixtures::CapturedTable,
    /// Right point table (`grp`, `scope`, `pos`, `tag`).
    right: crate::fixtures::CapturedTable,
}

/// Captured inputs for the tree `Axis` traversal replay.
#[derive(serde::Deserialize)]
struct AxisCaptureInput {
    /// Start nodes (`id`, `file`).
    starts: crate::fixtures::CapturedTable,
    /// Parent-child edge relation (`parent`, `child`, `file`).
    edges: crate::fixtures::CapturedTable,
    /// Admitted domain nodes (`id`, `file`).
    domain: crate::fixtures::CapturedTable,
}

/// Captured inputs for the multi-key skewed `Antijoin` replay.
#[derive(serde::Deserialize)]
struct AntijoinCaptureInput {
    /// Left input table.
    left: crate::fixtures::CapturedTable,
    /// Right input table.
    right: crate::fixtures::CapturedTable,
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
) -> Result<crate::fixtures::Invocation, ReplayError> {
    if capture.operation_count(operation)? != 1 {
        return Err(crate::fixtures::err(
            "expected one original band invocation",
        ));
    }
    let input: BandCaptureInput =
        serde_json::from_slice(capture.file("input.capture")?).map_err(crate::fixtures::err)?;
    let expected = crate::fixtures::validate_oracle(
        serde_json::from_slice(capture.file("expected.capture")?).map_err(crate::fixtures::err)?,
    )?;
    let (left_shape, left_table) = input.left.to_table()?;
    let (right_shape, right_table) = input.right.to_table()?;
    let alias_a = op::SourceAlias::Written("a".to_owned().into());
    let alias_b = op::SourceAlias::Written("b".to_owned().into());
    let eq_pred = and_expr(
        cmp_expr(
            op::Comparator::Equal,
            col_expr(alias_a.clone(), "grp"),
            col_expr(alias_b.clone(), "grp"),
        ),
        cmp_expr(
            op::Comparator::Equal,
            col_expr(alias_a.clone(), "scope"),
            col_expr(alias_b.clone(), "scope"),
        ),
    );
    let range_pred = and_expr(
        cmp_expr(
            op::Comparator::GreaterOrEqual,
            col_expr(alias_b.clone(), "pos"),
            col_expr(alias_a.clone(), "lo"),
        ),
        cmp_expr(
            op::Comparator::LessOrEqual,
            col_expr(alias_b.clone(), "pos"),
            col_expr(alias_a.clone(), "hi"),
        ),
    );
    let tag_pred = and_expr(
        cmp_expr(
            op::Comparator::Greater,
            col_expr(alias_a.clone(), "tag"),
            whole_expr(0),
        ),
        cmp_expr(
            op::Comparator::Greater,
            col_expr(alias_b.clone(), "tag"),
            whole_expr(0),
        ),
    );
    let call = op::OperatorCall::Select(op::SelectArguments {
        sources: vec![
            op::SelectSource {
                step: 0.into(),
                alias: alias_a.clone(),
            },
            op::SelectSource {
                step: 1.into(),
                alias: alias_b,
            },
        ],
        columns: op::SelectedColumns::Items(op::SharedItems::from(vec![
            select_item(alias_a.clone(), "grp", "grp"),
            select_item(alias_a.clone(), "scope", "scope"),
            select_item(alias_a.clone(), "lo", "lo"),
            select_item(alias_a, "hi", "hi"),
        ])),
        condition: op::RowCondition::Tested(op::SharedExpression::from(and_expr(
            and_expr(eq_pred, range_pred),
            tag_pred,
        ))),
        probe: op::ProbeMark::Probed(1.into()),
        count: op::CountMark::Unmarked,
    });

    Ok(crate::fixtures::Invocation {
        call,
        shapes: vec![left_shape, right_shape],
        tables: vec![left_table, right_table],
        oracle: expected,
    })
}

/// Run a captured multi-equality band join exercising `operators.kernel.select.band`.
pub(crate) struct BandReplay;
impl<
    Prefix: ryo_operators::prefix::interface::PrefixServicePort + 'static,
    Tree: ryo_tree::tree_read::interface::TreeReadServicePort,
    Words: ryo_symbols::intern::interface::InternServicePort,
    I: Instruments,
> ReplayCase<I, (I, Words, (Tree, Prefix))> for BandReplay
{
    const OPERATION: OperationId = OperationId::new("band");
    type Prepared = builder::Work<I, Tree, Words, Prefix>;
    type Expected = crate::fixtures::Oracle;
    type Output<'a>
        = Result<NodeTable<TestTable>, op::OperatorFault>
    where
        Self::Prepared: 'a;
    fn prepare(
        capture: &Capture,
        kit: (I, Words, (Tree, Prefix)),
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let (kit, dictionaries, file_tree) = kit;
        crate::fixtures::prepare_invocation(
            file_tree,
            dictionaries.clone(),
            band_invocation(
                capture,
                <Self as ReplayCase<I, (I, Words, (Tree, Prefix))>>::OPERATION,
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
        crate::fixtures::verify(expected, actual, checks);
    }
}

/// Run a captured transitive descendant `Axis` traversal over a multi-depth syntax forest.
pub(crate) struct AxisReplay;
impl<
    Prefix: ryo_operators::prefix::interface::PrefixServicePort + 'static,
    Tree: ryo_tree::tree_read::interface::TreeReadServicePort,
    Words: ryo_symbols::intern::interface::InternServicePort,
    I: Instruments,
> ReplayCase<I, (I, Words, (Tree, Prefix))> for AxisReplay
{
    const OPERATION: OperationId = OperationId::new("axis");
    type Prepared = builder::Work<I, Tree, Words, Prefix>;
    type Expected = crate::fixtures::Oracle;
    type Output<'a>
        = Result<NodeTable<TestTable>, op::OperatorFault>
    where
        Self::Prepared: 'a;
    fn prepare(
        capture: &Capture,
        kit: (I, Words, (Tree, Prefix)),
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let (kit, dictionaries, file_tree) = kit;
        if capture
            .operation_count(<Self as ReplayCase<I, (I, Words, (Tree, Prefix))>>::OPERATION)?
            != 1
        {
            return Err(crate::fixtures::err(
                "expected one original axis invocation",
            ));
        }
        let input: AxisCaptureInput =
            serde_json::from_slice(capture.file("input.capture")?).map_err(crate::fixtures::err)?;
        let expected = crate::fixtures::validate_oracle(
            serde_json::from_slice(capture.file("expected.capture")?)
                .map_err(crate::fixtures::err)?,
        )?;
        let (starts_shape, starts_table) = input.starts.to_table()?;
        let (edges_shape, edges_table) = input.edges.to_table()?;
        let (domain_shape, domain_table) = input.domain.to_table()?;
        let call = op::OperatorCall::Axis(op::AxisArguments {
            from: 0.into(),
            relation: 1.into(),
            direction: op::Direction::Descendant,
            domain: 2.into(),
            exists: op::ExistsMark::Unmarked,
        });
        let prepared = crate::fixtures::restore_bound(
            file_tree,
            dictionaries.clone(),
            &call,
            [
                op::PlanInput::Supplied(0.into()),
                op::PlanInput::Supplied(1.into()),
                op::PlanInput::Supplied(2.into()),
            ],
            &[starts_shape, edges_shape, domain_shape],
            vec![starts_table, edges_table, domain_table],
            kit,
        )
        .map_err(crate::fixtures::err)?;
        Ok(Preparation { prepared, expected })
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        builder::execute(state)
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        crate::fixtures::verify(expected, actual, checks);
    }
}

/// Run a captured multi-key `Antijoin` with a heavily skewed first key column.
pub(crate) struct AntijoinReplay;
impl<
    Prefix: ryo_operators::prefix::interface::PrefixServicePort + 'static,
    Tree: ryo_tree::tree_read::interface::TreeReadServicePort,
    Words: ryo_symbols::intern::interface::InternServicePort,
    I: Instruments,
> ReplayCase<I, (I, Words, (Tree, Prefix))> for AntijoinReplay
{
    const OPERATION: OperationId = OperationId::new("antijoin");
    type Prepared = builder::Work<I, Tree, Words, Prefix>;
    type Expected = crate::fixtures::Oracle;
    type Output<'a>
        = Result<NodeTable<TestTable>, op::OperatorFault>
    where
        Self::Prepared: 'a;
    fn prepare(
        capture: &Capture,
        kit: (I, Words, (Tree, Prefix)),
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let (kit, dictionaries, file_tree) = kit;
        if capture
            .operation_count(<Self as ReplayCase<I, (I, Words, (Tree, Prefix))>>::OPERATION)?
            != 1
        {
            return Err(crate::fixtures::err(
                "expected one original antijoin invocation",
            ));
        }
        let input: AntijoinCaptureInput =
            serde_json::from_slice(capture.file("input.capture")?).map_err(crate::fixtures::err)?;
        let expected = crate::fixtures::validate_oracle(
            serde_json::from_slice(capture.file("expected.capture")?)
                .map_err(crate::fixtures::err)?,
        )?;
        let (left_shape, left_table) = input.left.to_table()?;
        let (right_shape, right_table) = input.right.to_table()?;
        let call = op::OperatorCall::Antijoin(op::AntijoinArguments {
            left: 0.into(),
            right: 1.into(),
            left_on: input.left_on.into_iter().map(Into::into).collect(),
            right_on: input.right_on.into_iter().map(Into::into).collect(),
        });
        let prepared = crate::fixtures::restore_bound(
            file_tree,
            dictionaries.clone(),
            &call,
            [
                op::PlanInput::Supplied(0.into()),
                op::PlanInput::Supplied(1.into()),
            ],
            &[left_shape, right_shape],
            vec![left_table, right_table],
            kit,
        )
        .map_err(crate::fixtures::err)?;
        Ok(Preparation { prepared, expected })
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        builder::execute(state)
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        crate::fixtures::verify(expected, actual, checks);
    }
}

/// Decode one interned symbol word from `dictionary` into UTF-8 text.
fn decode_symbol(dictionary: &Dictionary, word: u64) -> Result<String, ReplayError> {
    let id = u32::try_from(word).map_err(crate::fixtures::err)?;
    let bytes: &[u8] = ryo_symbols::lookup::types::TextBytes::from(&dictionary[id.into()]).into();
    std::str::from_utf8(bytes)
        .map(str::to_owned)
        .map_err(crate::fixtures::err)
}

/// Decode one expanded capture output row into its comparable string/integer record.
fn decode_capture_row(
    row: &[u64],
    dictionary: &Dictionary,
) -> Result<CaptureExpectedRow, ReplayError> {
    let &[id, path_word, file, prefix_word, middle_word, leaf_word] = row else {
        return Err(crate::fixtures::err("unexpected capture output width"));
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
    Prefix: ryo_operators::prefix::interface::PrefixServicePort + 'static,
    Tree: ryo_tree::tree_read::interface::TreeReadServicePort,
    Words: ryo_symbols::intern::interface::InternServicePort,
    I: Instruments,
> ReplayCase<I, (I, Words, (Tree, Prefix))> for CaptureReplay
{
    const OPERATION: OperationId = OperationId::new("capture");
    type Prepared = builder::Work<I, Tree, Words, Prefix>;
    type Expected = CaptureExpected;
    type Output<'a>
        = Result<(NodeTable<TestTable>, &'a Dictionary), op::OperatorFault>
    where
        Self::Prepared: 'a;
    fn prepare(
        capture: &Capture,
        kit: (I, Words, (Tree, Prefix)),
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let (kit, dictionaries, file_tree) = kit;
        if capture
            .operation_count(<Self as ReplayCase<I, (I, Words, (Tree, Prefix))>>::OPERATION)?
            != 1
        {
            return Err(crate::fixtures::err(
                "expected one original capture invocation",
            ));
        }
        let input: CaptureReplayInput =
            serde_json::from_slice(capture.file("input.capture")?).map_err(crate::fixtures::err)?;
        let expected: CaptureExpected = serde_json::from_slice(capture.file("expected.capture")?)
            .map_err(crate::fixtures::err)?;
        let mut dictionary = dictionaries.layer(&FrozenDictionary::default());
        let shape = ryo_table::table::schema::Shape::from(vec![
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
            op::CaptureSeparator::Unwritten
        } else {
            op::CaptureSeparator::Written(input.separator.into())
        };
        let call = op::OperatorCall::Capture(op::CaptureArguments {
            from: 0.into(),
            path: "path".to_owned().into(),
            pattern: input.pattern.into(),
            captures: input.captures.into_iter().map(Into::into).collect(),
            separator,
        });
        let sources = [op::PlanInput::Supplied(0.into())];
        let prepared = builder::using_dictionary_bound(
            file_tree,
            dictionaries.clone(),
            &[(&call, &sources)],
            &[shape],
            vec![table],
            kit,
            dictionary,
        )
        .map_err(crate::fixtures::err)?;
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
        use ryo_table::stored_read::interface::StoredReadServicePort as _;
        let Ok((NodeTable::Materialized(table), dictionary)) = actual else {
            checks.check(
                "nonempty-output",
                Err(crate::fixtures::err("capture returned nonempty table")),
            );
            return;
        };
        let check = |holds: bool, label: &str| {
            if holds {
                Ok(())
            } else {
                Err(crate::fixtures::err(label))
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
pub(crate) fn measure(bencher: divan::Bencher<'_, '_>, size: u32, kind: op::OperatorName) {
    let mut work = crate::fixtures::checked(
        crate::test_operations::workload(kind, size, Off),
        "registered kernel binds",
    );
    let check = crate::fixtures::checked(builder::execute(&mut work), "registered kernel executes");
    assert!(
        !matches!(check, NodeTable::Absent),
        "registered kernel produced no result"
    );
    drop(check);
    op::run::service::ended(&mut work.worker);
    let wrapped = op::RunService::new(
        crate::fixtures::DirectKernel(builder::kernels(ryo_symbols::factory::new(Off), Off)),
        op::StopsService::new(
            op::FunctionItems::all(),
            builder::prefix(Off, &work.input.tree),
            Off,
        ),
        Off,
    );
    crate::fixtures::checked(
        op::Run::run(
            &wrapped,
            &work.plan,
            work.node,
            &mut work.worker,
            &mut work.input,
            &mut work.context,
        ),
        "wrapped kernel executes",
    );
    op::run::service::ended(&mut work.worker);
    bencher.bench_local(|| {
        let rows = crate::fixtures::checked(builder::execute(&mut work), "checked kernel executes");
        drop(std::hint::black_box(rows));
        op::run::service::ended(&mut work.worker);
    });
}

impl<Owner: ?Sized> ryo_replay::Counterexample<Owner> for CaptureExpected {
    fn change(&mut self) -> Result<(), ReplayError> {
        <Vec<String> as ryo_replay::Counterexample<Owner>>::change(&mut self.names)?;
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
physical_operation!(@bind Item, AxisReplay, "item.axis");
physical_operation!(@bind Item, CaptureReplay, "item.capture");
physical_operation!(@bind Item, AntijoinReplay, "item.antijoin");
physical_operation!(
    FirstRows,
    ProjectReplay,
    "run.first-rows",
    "ryo_operators::run::concepts::resources::service::first_rows"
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
pub(crate) struct IsolatedReplay<T, Scope = Item>(std::marker::PhantomData<(T, Scope)>);
impl<
    Bind: FnOnce(ryo_replay::ComponentKit, &Tree) -> Prefix,
    Prefix: ryo_operators::prefix::interface::PrefixServicePort + 'static,
    Tree: ryo_tree::tree_read::interface::TreeReadServicePort,
    Words: ryo_symbols::intern::interface::InternServicePort,
    T: ReplayCase<ryo_replay::ComponentKit, (ryo_replay::ComponentKit, Words, (Tree, Prefix))>,
    Scope: PhysicalOperation<T>,
> ReplayCase<ryo_replay::RecordingKit, (ryo_replay::RecordingKit, Words, (Tree, Bind))>
    for IsolatedReplay<T, Scope>
where
    T::Expected: ryo_replay::Counterexample<Self>,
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
        kit: (ryo_replay::RecordingKit, Words, (Tree, Bind)),
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let (kit, dictionaries, (file, bind)) = kit;
        let observer = Scope::POINT.map_or_else(|| kit.component(), |point| kit.at_point(point));
        let prefix = bind(observer.clone(), &file);
        let file_tree = (file, prefix);
        T::prepare(capture, (observer, dictionaries, file_tree))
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
