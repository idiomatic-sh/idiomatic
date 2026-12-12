//! Restore the captured filter and join graph for execution and planning.
use super::{and_expr, cmp_expr, col_expr, select_item, whole_expr};
use crate::{builder, tables::TestTable};
use instrumentation::Instruments;
use ryo_operators::{self as op, NodeTable};
use ryo_replay::{Capture, OperationId, OracleChecks, Preparation, ReplayCase, ReplayError};

/// Captured inputs for the two-step `Select` replay (1-source filter -> 2-source join + blind dedup).
#[derive(serde::Deserialize)]
struct SelectCaptureInput {
    /// Literal kind filter applied in the first 1-source `Select`.
    kind_filter: i64,
    /// Input node table filtered by the first `Select`.
    nodes: crate::suites::CapturedTable,
    /// Input call table joined by the second `Select`.
    calls: crate::suites::CapturedTable,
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
    nodes: (ryo_table::Shape, TestTable),
    /// Join input.
    calls: (ryo_table::Shape, TestTable),
}
impl SelectGraph {
    /// Decode captured tables before measuring any production work.
    pub(crate) fn decode(
        capture: &Capture,
        operation: OperationId,
    ) -> Result<(Self, crate::suites::Oracle), ReplayError> {
        if capture.operation_count(operation)? != 1 {
            return Err(crate::suites::err(
                "expected one original select invocation",
            ));
        }
        let input: SelectCaptureInput =
            serde_json::from_slice(capture.file("input.capture")?).map_err(crate::suites::err)?;
        let expected = crate::suites::validate_oracle(
            serde_json::from_slice(capture.file("expected.capture")?)
                .map_err(crate::suites::err)?,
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
    pub(crate) fn bind<I>(
        &self,
        kit: I,
        node_source: op::PlanInput<'_>,
    ) -> Result<builder::Work<I>, op::OperatorFault>
    where
        I: Instruments,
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
            rendered: std::collections::BTreeMap::new(),
            dictionary: ryo_symbols::intern::service::layer(
                &ryo_symbols::FrozenDictionary::default(),
            ),
            bytes: b"fixture text".to_vec(),
        };
        let kernels = builder::kernels(kit.clone());
        let plan = op::Prepare::prepare(
            &op::PrepareService::new(kernels.clone(), kit.clone()),
            &logical,
            &[],
            op::Resources::symbols(&mut context),
        )?;
        let prepared = builder::Work {
            driver: op::RunService::new(kernels, op::StopsService::new(kit.clone()), kit),
            plan,
            worker: op::run::service::open(
                &crate::tables::Store::<false>::default(),
                ryo_table::WorkerShare(1.into()),
            ),
            input: builder::Inputs {
                tables: vec![nodes_table, calls_table],
                hosted: Vec::new(),
                closed: false,
                file: 0.into(),
                fail_next_fill: false,
                tree: ryo_tree::FileTree::default(),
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
impl<I: Instruments> ReplayCase<I> for SelectReplay {
    const OPERATION: OperationId = OperationId::new("select");
    type Prepared = builder::Work<I>;
    type Expected = crate::suites::Oracle;
    type Output<'a>
        = Result<NodeTable<TestTable>, op::OperatorFault>
    where
        Self::Prepared: 'a;
    fn prepare(
        capture: &Capture,
        kit: I,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let (input, expected) = SelectGraph::decode(capture, <Self as ReplayCase<I>>::OPERATION)?;
        let prepared = input
            .bind(kit, op::PlanInput::Supplied(0.into()))
            .map_err(crate::suites::err)?;
        Ok(Preparation { prepared, expected })
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        builder::execute(state)
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        crate::suites::verify(expected, actual, checks);
    }
}
