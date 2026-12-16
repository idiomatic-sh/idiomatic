//! Verify closed partition-keyed subgraph detection and frame-slot vacancy checks.
use super::interface::SubgraphServicePort as _;
use super::schema::{PartitionEntry, SlotAvailability};
use super::service::subgraph_slots_availability;
use crate::compare::types::ExpressionPair;
use crate::kernels::concepts::keyed::schema::NullKeyPolicy;
use crate::operands::types::{SelectItem, SharedItems};
use crate::prepare::concepts::logical_program::interface::LogicalProgramServicePort as _;
use crate::prepare::concepts::subgraph::service as subgraph;
use crate::prepare::interface::PrepareServicePort as _;
use crate::prepare::types::LogicalProgram;
use crate::prepare::types::{LogicalNode, PlanInput, PlanInputList, StepScope};
use crate::run::interface::RunServicePort as _;
use crate::steps::types::PlanNodeId;
use crate::test_tables::TestTable;
use crate::{
    compare::types::Comparator, compare::types::ExpressionColumn, compare::types::PlanExpression,
    compare::types::PlanNumber, compare::types::RowComparison, compare::types::SourceAlias,
    operands::types::CountMark, operands::types::ProbeMark, operands::types::RowCondition,
    operands::types::SelectSource, operands::types::SelectedColumns,
    operator_catalog::types::OperatorCall, operator_catalog::types::OperatorName,
    operator_catalog::types::SelectArguments, run::types::NodeTable, test_operations, test_worker,
};
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_relations::catalog::types::Relation;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::lookup::types::FrozenDictionary;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, ShapeColumn};
use ryo_table::worker_tables::interface::WorkerTablesServicePort as _;
use std::ops::Index;
use std::sync::Arc;

#[test]
fn slot_availability_and_partition_entry_respect_memo_state() {
    let mut work =
        test_operations::workload(OperatorName::Select, 3, Off).expect("select workload");
    assert_eq!(
        subgraph_slots_availability(work.worker.frame(), &[work.node]),
        SlotAvailability::Vacant
    );
    let _entry = subgraph::compute_static_partition_entry(&work.plan, work.node, 0.into());
    let output = test_worker::execute(&mut work).expect("select executes");
    assert!(matches!(
        output,
        NodeTable::Materialized(_) | NodeTable::Empty
    ));
    assert_eq!(
        subgraph_slots_availability(work.worker.frame(), &[work.node]),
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
    let items: Arc<[SelectItem]> = Arc::from(vec![SelectItem {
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
        columns: SelectedColumns::Items(SharedItems::from(items)),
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
        relation: Relation::SyntaxTree,
        slot: 0.into(),
    };
    let filter_inputs = [catalog_input];
    let join_inputs = [
        PlanInput::Node(PlanNodeId::from(0)),
        PlanInput::Node(PlanNodeId::from(0)),
    ];
    let builder = crate::prepare::concepts::logical_program::factory::new(Off);
    let mut logical = LogicalProgram::default();
    builder.input(&mut logical, catalog_input, base_shape);
    let filtered_id = builder.node(
        &mut logical,
        LogicalNode {
            call: &filter_call,
            inputs: PlanInputList(&filter_inputs),
            scope: StepScope::PerFile,
        },
    );
    let join_id = builder.node(
        &mut logical,
        LogicalNode {
            call: &self_join_call,
            inputs: PlanInputList(&join_inputs),
            scope: StepScope::PerFile,
        },
    );
    builder.emit(&mut logical, 0.into(), join_id, 0.into());
    let mut dictionary = ryo_symbols::factory::new(Off).layer(&FrozenDictionary::default());
    let plan = crate::builder::planner(
        crate::test_kernels::worker(ryo_symbols::factory::new(Off), Off),
        ryo_symbols::factory::new(Off),
        crate::builder::relation_catalog(Off),
        crate::builder::prefix_compiler(ryo_symbols::factory::new(Off), Off),
        Off,
    )
    .prepare(&logical, &[], &mut dictionary)
    .expect("prepare self-join graph");
    let entry = subgraph::compute_static_partition_entry(&plan, join_id, 0.into())
        .expect("self-join root forms a single-entry partition subgraph");
    assert_eq!(entry.entry_id, join_id);
    assert_eq!(usize::from(entry.keyed_source), 1);
    assert_eq!(entry.subgraph_nodes.as_ref(), &[join_id]);
    assert_eq!(
        entry.external_nodes.as_ref(),
        &[filtered_id],
        "unpartitioned left self-join edge must prune shared producer into external_nodes"
    );
}

#[test]
fn restrict_source_preserves_order_and_distinguishes_empty_skipped_and_missing() {
    let kit = Recorder::default();
    let owner = crate::test_kernels::worker(ryo_symbols::factory::new(Off), kit.clone());
    let mut work =
        test_operations::workload(OperatorName::Select, 128, Off).expect("select workload");
    let node = Index::index(work.plan.as_ref(), work.node);
    let OperatorCall::Select(arguments) = &node.call else {
        panic!("expected a select")
    };
    let entry = PartitionEntry {
        entry_id: work.node,
        entry_node: node,
        entry_args: arguments,
        keyed_source: 0.into(),
        keyed_col: 0.into(),
        external_nodes: &[],
        subgraph_nodes: &[work.node],
    };
    let data = &work.input.tables[0];
    let key_shape = crate::test_dispatch::numeric_shape(1);
    let mut restrict = |boundary: &PartitionEntry<'_>, rows: &[&[u64]], source: &TestTable| {
        let table = TestTable::from_rows(&key_shape, rows);
        let keys = work.worker.as_ref().each_key(&table, 0.into());
        let reader = work.worker.as_ref().read(source);
        owner.restrict_source(
            work.worker.frame_mut(),
            boundary,
            &reader,
            keys,
            NullKeyPolicy::SkipNull,
        )
    };
    let keys: [&[u64]; 3] = [&[9], &[2], &[9]];
    let Ok(NodeTable::Materialized(table)) = restrict(&entry, &keys, data) else {
        panic!("two matching rows")
    };
    let original = data.rows_as_words();
    assert_eq!(
        table.rows_as_words(),
        [original[2].clone(), original[9].clone()]
    );
    assert!(matches!(
        restrict(&entry, &[&[u64::MAX]], data),
        Ok(NodeTable::Empty)
    ));
    let tiny = test_operations::workload(OperatorName::Select, 127, Off).expect("small input");
    assert!(matches!(
        restrict(&entry, &keys, &tiny.input.tables[0]),
        Ok(NodeTable::Absent)
    ));
    let missing = PartitionEntry {
        keyed_source: usize::MAX.into(),
        ..entry
    };
    assert!(matches!(
        restrict(&missing, &keys, data),
        Err(crate::operator_catalog::errors::OperatorFault::MissingInput)
    ));
    let snapshot = kit.snapshot().expect("all restriction decisions close");
    let point = &snapshot.threads[&std::thread::current().id()].points["ryo_operators::kernels::concepts::subgraph::service::restrict_source"];
    assert_eq!(point.calls, 4);
    for name in ["Selected", "Empty", "Skipped", "Failed"] {
        assert_eq!(point.outcomes[name], 1);
    }
}
