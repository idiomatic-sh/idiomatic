//! Verify closed partition-keyed subgraph detection and frame-slot vacancy checks.
use super::interface::PartitionBindingServicePort;
use super::schema::{PartitionEntry, PartitionLookup, SlotAvailability};
use crate::compare::types::ExpressionPair;
use crate::frame_owner::interface::FrameOwnerServicePort as _;
use crate::kernels::concepts::partition_filter::interface::PartitionFilterServicePort as _;
use crate::kernels::concepts::partition_probe::interface::PartitionProbeServicePort as _;
use crate::operands::types::NullKeyPolicy;
use crate::operands::types::{SelectItem, SharedItems};
use crate::prepare::concepts::logical_program::interface::LogicalProgramServicePort as _;
use crate::prepare::schema::PartitionRoot;
use crate::prepare::types::StaticPartitionEntry;
use crate::prepare::types_test as prepared;

use crate::prepare::interface::PrepareServicePort as _;
use crate::prepare::types::LogicalProgram;
use crate::prepare::types::{LogicalNode, PlanInput, PlanInputList, StepScope};
use crate::prepare::types::{PartitionTarget, PreparedProgram};
use crate::run::interface::RunServicePort as _;
use crate::run::service_test::{Calls, ScanRecorder};
use crate::run::types::{AdmittedSubjects, FileBuffers, RunPhase};
use crate::run::types::{
    FrameColoring, FrameSlot, FrameSlotEntry, NodeRows, SlotColoring, SlotDirty,
};
use crate::steps::types::PlanNodeId;
use crate::test_tables::{Store, TestTable};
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
    let events = Recorder::default();
    check(&super::factory::new(
        ScanRecorder {
            scope: "partition slots",
            events: events.clone(),
        },
        crate::run::concepts::writers::factory::new(Off),
    ));
    assert_eq!(
        events,
        Calls(
            "ryo_operators::kernels::concepts::partition_binding::service::slots",
            2
        )
    );
}

fn check(service: &impl PartitionBindingServicePort<Kit = ScanRecorder>) {
    assert_eq!(service.observer().scope, "partition slots");
    check_slots(service);
}

fn check_slots<B>(policy: &B)
where
    B: PartitionBindingServicePort,
{
    let mut work =
        test_operations::workload(OperatorName::Select, 3, Off).expect("select workload");
    assert_eq!(
        B::Probe::from((policy, work.worker.frame())).slots(&[work.node]),
        SlotAvailability::Vacant
    );
    let output = test_worker::execute(&mut work).expect("select executes");
    assert!(matches!(
        output,
        NodeTable::Materialized(_) | NodeTable::Empty
    ));
    assert_eq!(
        B::Probe::from((policy, work.worker.frame())).slots(&[work.node]),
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
    let mut dictionary = crate::kernel_fixture::symbols(Off).layer(&FrozenDictionary::default());
    let mut plan = crate::run_factory::planner(
        crate::test_kernels::worker(crate::kernel_fixture::symbols(Off), Off),
        crate::kernel_fixture::symbols(Off),
        crate::run_factory::relation_catalog(Off),
        crate::run_factory::prefix_compiler(crate::kernel_fixture::symbols(Off), Off),
        Off,
    )
    .prepare(&logical, &[], &mut dictionary)
    .expect("prepare self-join graph");
    let entry = Option::<StaticPartitionEntry>::from(PartitionRoot(&plan, join_id, 0.into()))
        .expect("self-join root forms a single-entry partition subgraph");
    assert_eq!(entry.entry_id, join_id);
    assert_eq!(usize::from(entry.keyed_source), 1);
    assert_eq!(entry.subgraph_nodes.as_ref(), &[join_id]);
    assert_eq!(
        entry.external_nodes.as_ref(),
        &[filtered_id],
        "unpartitioned left self-join edge must prune shared producer into external_nodes"
    );
    // The emitted join has no downstream probe. Register its boundary as
    // a consumer would, keeping the graph independent of cost thresholds.
    let previous = prepared::edit_graph(&mut plan).partition_subgraphs.insert(
        PartitionTarget {
            node: join_id,
            column: 0.into(),
        },
        entry,
    );
    assert!(previous.is_none());
    let binding = super::factory::new(Off, crate::run::concepts::writers::factory::new(Off));
    check_lookup(&binding, &plan, join_id, filtered_id);
    check_shared_slot(&binding, &plan, join_id, filtered_id);
}

fn check_lookup<B>(binding: &B, plan: &PreparedProgram, root: PlanNodeId, external: PlanNodeId)
where
    B: PartitionBindingServicePort,
{
    let mut frame = FileBuffers::from(Store::<false>::default());
    let file = RunPhase::File(0.into());
    let after = RunPhase::AfterLastFile(AdmittedSubjects(&[]));
    {
        let probe = B::Probe::from((binding, &frame));
        let PartitionLookup::Ready(boundary) = probe.lookup(plan, &file, root, 0.into(), 1.into())
        else {
            panic!("vacant partition must admit the self join")
        };
        assert_eq!(boundary.entry_id, root);
        assert_eq!(boundary.external_nodes, &[external]);
        assert_eq!(boundary.subgraph_nodes, &[root]);
        assert_eq!(usize::from(boundary.keyed_source), 1);
        assert!(matches!(
            probe.lookup(plan, &after, root, 0.into(), 1.into()),
            PartitionLookup::Unavailable
        ));
        assert!(matches!(
            probe.lookup(plan, &file, root, 1.into(), 1.into()),
            PartitionLookup::Unavailable
        ));
    }
    assert!(frame.scratch.protected.insert(root));
    let probe = B::Probe::from((binding, &frame));
    assert_eq!(probe.slots(&[root]), SlotAvailability::Vacant);
    assert!(matches!(
        probe.lookup(plan, &file, root, 0.into(), 1.into()),
        PartitionLookup::Unavailable
    ));
}

fn check_shared_slot<B>(binding: &B, plan: &PreparedProgram, root: PlanNodeId, external: PlanNodeId)
where
    B: PartitionBindingServicePort,
{
    let mut frame = FileBuffers::from(Store::<false>::default());
    let file = RunPhase::File(0.into());
    let slot = FrameSlot(0);
    frame.scratch.coloring = FrameColoring::Colored(Arc::new(SlotColoring {
        node_to_slot: Box::new([slot, slot]),
        slot_count: 1_usize.into(),
        ..SlotColoring::default()
    }));
    frame.scratch.frame.push(FrameSlotEntry {
        owner: external,
        value: NodeTable::Empty,
        dirty: SlotDirty::Queued,
    });
    frame.scratch.frame_dirty.push(slot);
    // The root has no rows, but using its physical slot would evict the producer.
    assert!(matches!(NodeRows::from((&frame, root)), NodeRows::Absent));
    assert!(matches!(
        NodeRows::from((&frame, external)),
        NodeRows::Empty
    ));
    let collision = B::Probe::from((binding, &frame));
    assert_eq!(collision.slots(&[root]), SlotAvailability::Occupied);
    assert!(matches!(
        collision.lookup(plan, &file, root, 0.into(), 1.into()),
        PartitionLookup::Unavailable
    ));
    drop(collision);
    frame.scratch.frame[0].value = NodeTable::Absent;
    let released = B::Probe::from((binding, &frame));
    assert_eq!(released.slots(&[root]), SlotAvailability::Vacant);
    assert!(matches!(
        released.lookup(plan, &file, root, 0.into(), 1.into()),
        PartitionLookup::Ready(_)
    ));
    drop(released);
    frame.scratch.frame[0].owner = root;
    frame.scratch.frame[0].value = NodeTable::Empty;
    assert!(matches!(NodeRows::from((&frame, root)), NodeRows::Empty));
    assert!(matches!(
        B::Probe::from((binding, &frame)).lookup(plan, &file, root, 0.into(), 1.into()),
        PartitionLookup::Unavailable
    ));
}

#[test]
fn restrict_source_preserves_order_and_distinguishes_empty_skipped_and_missing() {
    let kit = Recorder::default();
    check_restriction(&super::factory::new(
        kit.clone(),
        crate::run::concepts::writers::factory::new(kit.clone()),
    ));
    let snapshot = kit.snapshot().expect("all restriction decisions close");
    let point = &snapshot.threads[&std::thread::current().id()].points["ryo_operators::kernels::concepts::partition_binding::service::restrict_source"];
    assert_eq!(point.calls, 4);
    for name in ["Selected", "Empty", "Skipped", "Failed"] {
        assert_eq!(point.outcomes[name], 1);
    }
}

fn check_restriction<B>(owner: &B)
where
    B: PartitionBindingServicePort,
{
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
        B::Filter::from((owner, work.worker.frame_owner().lend(), &reader)).restrict_source(
            boundary,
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
}
