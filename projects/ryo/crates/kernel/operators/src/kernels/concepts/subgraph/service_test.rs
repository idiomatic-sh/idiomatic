//! Verify closed partition-keyed subgraph detection and frame-slot vacancy checks.
use super::schema::SlotAvailability;
use super::service::{partition_subgraph_entry, subgraph_slots_availability};
use crate::compare::types::ExpressionPair;
use crate::operator_catalog::concepts::arguments::types::{ItemStorage, SelectItem, SharedItems};
use crate::prepare::interface::Prepare as _;
use crate::prepare::service::{self as preparing, PrepareService};
use crate::prepare::types::{LogicalNode, PlanInput, PlanInputList, PlanNodeId, StepScope};
use crate::run::types::RunPhase;
use crate::test_operations::workload;
use crate::test_worker::{self, execute};
use crate::{
    Comparator, CountMark, ExpressionColumn, NodeTable, OperatorCall, OperatorName, PlanExpression,
    PlanNumber, ProbeMark, RowComparison, RowCondition, SelectArguments, SelectSource,
    SelectedColumns, SourceAlias,
};
use instrumentation::Off;
use ryo_table::{CellKind, Shape, ShapeColumn};

#[test]
fn slot_availability_and_partition_entry_respect_memo_state() {
    let mut work = workload(OperatorName::Select, 3, Off).expect("select workload");
    assert_eq!(
        subgraph_slots_availability(&work.worker, &[work.node]),
        SlotAvailability::Vacant
    );
    let _entry = partition_subgraph_entry(
        &work.plan,
        &work.worker,
        &RunPhase::File(0.into()),
        work.node,
        0.into(),
    )
    .expect("partition_subgraph_entry succeeds on valid node");
    let output = execute(&mut work).expect("select executes");
    assert!(matches!(
        output,
        NodeTable::Materialized(_) | NodeTable::Empty
    ));
    assert_eq!(
        subgraph_slots_availability(&work.worker, &[work.node]),
        SlotAvailability::Occupied
    );
}

fn aliased_col(alias: &str, column: &str) -> PlanExpression {
    PlanExpression::Column(ExpressionColumn {
        alias: SourceAlias::Written(alias.to_owned().into()),
        column: column.to_owned().into(),
    })
}

fn self_join_operator() -> OperatorCall {
    let items: std::sync::Arc<[SelectItem]> = std::sync::Arc::from(vec![SelectItem {
        name: "param".to_owned().into(),
        value: aliased_col("r", "param"),
    }]);
    OperatorCall::Select(SelectArguments {
        sources: vec![
            SelectSource {
                alias: SourceAlias::Written("l".to_owned().into()),
                step: 0.into(),
            },
            SelectSource {
                alias: SourceAlias::Written("r".to_owned().into()),
                step: 1.into(),
            },
        ],
        columns: SelectedColumns::Items(SharedItems::from(ItemStorage(items))),
        condition: RowCondition::Tested(
            PlanExpression::And(ExpressionPair {
                left: Box::new(PlanExpression::Compare(RowComparison {
                    comparator: Comparator::Equal,
                    left: Box::new(aliased_col("l", "group")),
                    right: Box::new(aliased_col("r", "group")),
                })),
                right: Box::new(PlanExpression::Compare(RowComparison {
                    comparator: Comparator::Less,
                    left: Box::new(aliased_col("l", "ord")),
                    right: Box::new(aliased_col("r", "ord")),
                })),
            })
            .into(),
        ),
        count: CountMark::Unmarked,
        probe: ProbeMark::Unmarked,
    })
}

#[test]
fn unpartitioned_self_join_edge_prunes_shared_producer_out_of_subgraph() {
    let base_shape = Shape::from(vec![
        ShapeColumn {
            name: "group".to_owned().into(),
            kind: CellKind::Node,
        },
        ShapeColumn {
            name: "param".to_owned().into(),
            kind: CellKind::Node,
        },
        ShapeColumn {
            name: "ord".to_owned().into(),
            kind: CellKind::Number,
        },
    ]);
    let filter_call = OperatorCall::Select(SelectArguments {
        sources: vec![SelectSource {
            alias: SourceAlias::Unwritten,
            step: 0.into(),
        }],
        columns: SelectedColumns::All,
        condition: RowCondition::Tested(
            PlanExpression::Compare(RowComparison {
                comparator: Comparator::GreaterOrEqual,
                left: Box::new(PlanExpression::Column(ExpressionColumn {
                    alias: SourceAlias::Unwritten,
                    column: "ord".to_owned().into(),
                })),
                right: Box::new(PlanExpression::Number(PlanNumber::Whole(0_i64.into()))),
            })
            .into(),
        ),
        count: CountMark::Unmarked,
        probe: ProbeMark::Unmarked,
    });
    let self_join_call = self_join_operator();
    let catalog_input = PlanInput::Catalog {
        input: 0.into(),
        relation: ryo_relations::Relation::SyntaxTree,
        slot: 0.into(),
    };
    let filter_inputs = [catalog_input];
    let join_inputs = [
        PlanInput::Node(PlanNodeId::from(0)),
        PlanInput::Node(PlanNodeId::from(0)),
    ];
    let mut logical = preparing::logical_program();
    preparing::input(&mut logical, catalog_input, base_shape);
    let filtered_id = preparing::node(
        &mut logical,
        LogicalNode {
            call: &filter_call,
            inputs: PlanInputList(&filter_inputs),
            scope: StepScope::PerFile,
        },
    );
    let join_id = preparing::node(
        &mut logical,
        LogicalNode {
            call: &self_join_call,
            inputs: PlanInputList(&join_inputs),
            scope: StepScope::PerFile,
        },
    );
    preparing::emit(&mut logical, 0.into(), join_id, 0.into());
    let mut dictionary =
        ryo_symbols::intern::service::layer(&ryo_symbols::FrozenDictionary::default());
    let plan = PrepareService::new(test_worker::kernels(Off), Off)
        .prepare(&logical, &[], &mut dictionary)
        .expect("prepare self-join graph");
    let worker = crate::run::service::open(
        &crate::test_tables::Store::<false>::default(),
        ryo_table::WorkerShare(1.into()),
    );
    let entry =
        partition_subgraph_entry(&plan, &worker, &RunPhase::File(0.into()), join_id, 0.into())
            .expect("partition_subgraph_entry succeeds")
            .expect("self-join root forms a single-entry partition subgraph");
    assert_eq!(entry.entry_id, join_id);
    assert_eq!(usize::from(entry.keyed_source), 1);
    assert_eq!(entry.subgraph_nodes, vec![join_id]);
    assert_eq!(
        entry.external_nodes,
        vec![filtered_id],
        "unpartitioned left self-join edge must prune shared producer into external_nodes"
    );
}
