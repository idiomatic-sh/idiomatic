//! Verify static closed partition-keyed subgraph precomputation at prepare time.
use super::interface::SubgraphServicePort;
use crate::prepare::schema::PartitionRoot;
use crate::prepare::types::StaticPartitionEntry;
use crate::prepare::types_test as prepared;

use crate::operands::types::{
    CountMark, OrderComparison, OrderKind, ProbeMark, RowCondition, SelectSource, SelectedColumns,
    SortDirection,
};
use crate::prepare::concepts::logical_program::interface::LogicalProgramServicePort as _;
use crate::prepare::interface::PrepareServicePort as _;
use crate::prepare::types::LogicalProgram;
use crate::prepare::types::{
    FaultRisk, LogicalNode, PartitionTarget, PlanInput, PlanInputList, PreparedProgram,
    ProbeReachability, StepScope,
};
use crate::run::service_test::Calls;
use crate::snapshot::interface::SnapshotServicePort as _;
use crate::worker::interface::WorkerServicePort as _;
use crate::{
    compare::types::SourceAlias, operator_catalog::types::AntijoinArguments,
    operator_catalog::types::OperatorCall, operator_catalog::types::OrderArguments,
    operator_catalog::types::SelectArguments, operator_catalog::types::SpanBetweenArguments,
    test_worker,
};
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_relations::catalog::types::Relation;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::lookup::types::FrozenDictionary;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, ShapeColumn};
use ryo_tree::tree_read::interface::TreeReadServicePort as _;
use std::ops::Index;

#[test]
fn empty_program_has_no_precomputed_partition_subgraphs() {
    let mut program = PreparedProgram::default();
    let kit = Recorder::default();
    let planner = super::factory::new(kit.clone());
    planner.precompute_partition_subgraphs(&mut program);
    assert!(program.as_ref().partition_subgraphs.is_empty());
    let snapshot = kit.snapshot().expect("empty plan closes");
    let points = &snapshot.threads[&std::thread::current().id()].points;
    let measured = &points["ryo_operators::prepare::concepts::subgraph::service::precompute_partition_subgraphs"];
    assert_eq!(measured.calls, 1);
    assert_eq!(measured.counts["rows_in"], 0);
    assert_eq!(measured.counts["rows_out"], 0);
    assert!(
        Option::<StaticPartitionEntry>::from(PartitionRoot(&program, 0.into(), 0.into())).is_none()
    );
}

fn pass_through_select() -> OperatorCall {
    OperatorCall::Select(SelectArguments {
        sources: vec![SelectSource {
            alias: SourceAlias::Unwritten,
            step: 0.into(),
        }],
        columns: SelectedColumns::All,
        condition: RowCondition::Every,
        count: CountMark::Unmarked,
        probe: ProbeMark::Unmarked,
    })
}

#[test]
fn order_partition_entry_allows_key_column_and_rejects_passthrough_column() {
    let base_shape = Shape::from(vec![
        ShapeColumn {
            name: "grp".to_owned().into(),
            kind: CellKind::Node,
        },
        ShapeColumn {
            name: "val".to_owned().into(),
            kind: CellKind::Number,
        },
    ]);
    let select_call = pass_through_select();
    let order_call = OperatorCall::Order(OrderArguments {
        from: 0.into(),
        keys: vec!["grp".to_owned().into()],
        by: vec![OrderComparison {
            column: "val".to_owned().into(),
            kind: OrderKind::Number,
            direction: SortDirection::Ascending,
        }],
        position: "pos".to_owned().into(),
        rank: "rank".to_owned().into(),
        step: "step".to_owned().into(),
    });
    let catalog = PlanInput::Catalog {
        input: 0.into(),
        relation: Relation::SyntaxTree,
        slot: 0.into(),
    };
    let select_inputs = [catalog];
    let builder = crate::prepare::concepts::logical_program::factory::new(Off);
    let mut logical = LogicalProgram::default();
    builder.input(&mut logical, catalog, base_shape);
    let select_id = builder.node(
        &mut logical,
        LogicalNode {
            call: &select_call,
            inputs: PlanInputList(&select_inputs),
            scope: StepScope::PerFile,
        },
    );
    let order_inputs = [PlanInput::Node(select_id)];
    let order_id = builder.node(
        &mut logical,
        LogicalNode {
            call: &order_call,
            inputs: PlanInputList(&order_inputs),
            scope: StepScope::PerFile,
        },
    );
    builder.emit(&mut logical, 0.into(), order_id, 0.into());
    let mut dictionary = crate::kernel_fixture::symbols(Off).layer(&FrozenDictionary::default());
    let plan = crate::run_factory::planner(
        test_worker::kernels(crate::kernel_fixture::symbols(Off), Off),
        crate::kernel_fixture::symbols(Off),
        crate::run_factory::relation_catalog(Off),
        crate::run_factory::prefix_compiler(crate::kernel_fixture::symbols(Off), Off),
        Off,
    )
    .prepare(&logical, &[], &mut dictionary)
    .expect("prepare order graph");
    assert!(
        Option::<StaticPartitionEntry>::from(PartitionRoot(&plan, order_id, 0.into())).is_some(),
        "Order partition key column must be admitted into static partition entry"
    );
    assert!(
        Option::<StaticPartitionEntry>::from(PartitionRoot(&plan, order_id, 1.into())).is_none(),
        "Order non-key pass-through column must be rejected to avoid corrupting rank/step"
    );
    assert!(
        Option::<StaticPartitionEntry>::from(PartitionRoot(&plan, order_id, 2.into())).is_none(),
        "Order generated rank column must be rejected"
    );
}

#[test]
fn span_between_is_marked_may_fault_and_excluded_from_partition_subgraph() {
    let base_shape = Shape::from(vec![
        ShapeColumn {
            name: "id".to_owned().into(),
            kind: CellKind::Node,
        },
        ShapeColumn {
            name: "left".to_owned().into(),
            kind: CellKind::Span,
        },
        ShapeColumn {
            name: "right".to_owned().into(),
            kind: CellKind::Span,
        },
    ]);
    let select_call = pass_through_select();
    let span_call = OperatorCall::SpanBetween(SpanBetweenArguments {
        from: 0.into(),
        start: "left".to_owned().into(),
        end: "right".to_owned().into(),
        output: "merged".to_owned().into(),
    });
    let catalog = PlanInput::Catalog {
        input: 0.into(),
        relation: Relation::SyntaxTree,
        slot: 0.into(),
    };
    let select_inputs = [catalog];
    let builder = crate::prepare::concepts::logical_program::factory::new(Off);
    let mut logical = LogicalProgram::default();
    builder.input(&mut logical, catalog, base_shape);
    let select_id = builder.node(
        &mut logical,
        LogicalNode {
            call: &select_call,
            inputs: PlanInputList(&select_inputs),
            scope: StepScope::PerFile,
        },
    );
    let span_inputs = [PlanInput::Node(select_id)];
    let span_id = builder.node(
        &mut logical,
        LogicalNode {
            call: &span_call,
            inputs: PlanInputList(&span_inputs),
            scope: StepScope::PerFile,
        },
    );
    builder.emit(&mut logical, 0.into(), span_id, 0.into());
    let mut dictionary = crate::kernel_fixture::symbols(Off).layer(&FrozenDictionary::default());
    let plan = crate::run_factory::planner(
        test_worker::kernels(crate::kernel_fixture::symbols(Off), Off),
        crate::kernel_fixture::symbols(Off),
        crate::run_factory::relation_catalog(Off),
        crate::run_factory::prefix_compiler(crate::kernel_fixture::symbols(Off), Off),
        Off,
    )
    .prepare(&logical, &[], &mut dictionary)
    .expect("prepare span-between graph");
    assert_eq!(
        Index::index(plan.as_ref(), span_id)
            .profile
            .subgraph_may_fault,
        FaultRisk::MayFault,
        "SpanBetween has data-dependent InvalidSpan and must be marked FaultRisk::MayFault"
    );
    assert!(
        Option::<StaticPartitionEntry>::from(PartitionRoot(&plan, span_id, 0.into())).is_none(),
        "SpanBetween must not be admitted into static partition subgraphs"
    );
}

#[test]
fn antijoin_publishes_its_right_partition_and_reaches_only_heavy_probes() {
    check(&super::factory::new(Off), 11, ProbeReachability::None);
    check(
        &super::factory::new(Off),
        12,
        ProbeReachability::HeavyPartition,
    );
    let kit = Recorder::default();
    check(
        &super::factory::new(kit.clone()),
        11,
        ProbeReachability::None,
    );
    check(
        &super::factory::new(kit.clone()),
        12,
        ProbeReachability::HeavyPartition,
    );
    assert_eq!(
        kit,
        Calls(
            "ryo_operators::prepare::concepts::subgraph::service::precompute_partition_subgraphs",
            2
        )
    );
}

fn check(subgraphs: &impl SubgraphServicePort, count: u32, expected: ProbeReachability) {
    let words = crate::kernel_fixture::symbols(Off);
    let mut dictionary = words.layer(&FrozenDictionary::default());
    let service = crate::run_factory::planner(
        test_worker::kernels(words.clone(), Off),
        words.clone(),
        crate::run_factory::relation_catalog(Off),
        crate::run_factory::prefix_compiler(words, Off),
        Off,
    );
    let select = pass_through_select();
    let (anti, catalog) = antijoin_inputs();
    let builder = crate::prepare::concepts::logical_program::factory::new(Off);
    let mut logical = LogicalProgram::default();
    builder.input(
        &mut logical,
        catalog,
        Shape::from(vec![ShapeColumn {
            name: "id".to_owned().into(),
            kind: CellKind::Node,
        }]),
    );
    let links: Vec<_> = std::iter::once([catalog])
        .chain((0..count - 1).map(|id| [PlanInput::Node(id.into())]))
        .collect();
    for link in &links {
        let _node = builder.node(
            &mut logical,
            LogicalNode {
                call: &select,
                inputs: PlanInputList(link),
                scope: StepScope::PerFile,
            },
        );
    }
    let last = (count - 1).into();
    let inputs = [catalog, PlanInput::Node(last)];
    let join = builder.node(
        &mut logical,
        LogicalNode {
            call: &anti,
            inputs: PlanInputList(&inputs),
            scope: StepScope::PerFile,
        },
    );
    builder.emit(&mut logical, 0.into(), join, 0.into());
    let mut plan = service
        .prepare(&logical, &[], &mut dictionary)
        .expect("closed right partition");
    let partitions = &plan.as_ref().partition_subgraphs;
    assert_eq!(partitions.len(), 1);
    let entry = &partitions[&PartitionTarget {
        node: last,
        column: 0.into(),
    }];
    assert_eq!(entry.entry_id, 0.into());
    assert_eq!(entry.subgraph_nodes.len(), links.len());
    verify_snapshot(&plan);
    assert_eq!(
        Index::index(plan.as_ref(), last).profile.probe_reachable,
        expected
    );
    assert_eq!(
        Index::index(plan.as_ref(), join).profile.probe_reachable,
        expected
    );

    prepared::edit_graph(&mut plan).partition_subgraphs.clear();
    for node in &mut prepared::edit_graph(&mut plan).nodes {
        node.profile.probe_reachable = ProbeReachability::None;
    }
    let branch = ClosedBranch {
        target: PartitionTarget {
            node: last,
            column: 0.into(),
        },
        members: (0..count).collect(),
    };
    assert_ne!(plan, branch);
    subgraphs.precompute_partition_subgraphs(&mut plan);
    assert_eq!(plan, branch);
    assert_eq!(
        Index::index(plan.as_ref(), last).profile.probe_reachable,
        expected
    );
    assert_eq!(
        Index::index(plan.as_ref(), join).profile.probe_reachable,
        expected
    );
}

/// The right input consists of the select chain alone, with one catalog boundary.
#[derive(Debug)]
struct ClosedBranch {
    target: PartitionTarget,
    members: Vec<u32>,
}

impl PartialEq<ClosedBranch> for PreparedProgram {
    fn eq(&self, other: &ClosedBranch) -> bool {
        let partitions = &self.as_ref().partition_subgraphs;
        let Some(entry) = partitions.get(&other.target) else {
            return false;
        };
        // Partition membership comes from a hash map, so its order is unspecified.
        let mut members: Vec<_> = entry
            .subgraph_nodes
            .iter()
            .copied()
            .map(u32::from)
            .collect();
        members.sort_unstable();
        partitions.len() == 1
            && entry.entry_id == 0.into()
            && entry.keyed_source == 0.into()
            && entry.keyed_col == 0.into()
            && entry.external_nodes.is_empty()
            && members == other.members
    }
}

fn verify_snapshot(plan: &PreparedProgram) {
    let codec = test_worker::worker(Off, test_worker::empty_tree().lookup().clone()).snapshots();
    let snapshot = codec.snapshot_prepared(plan);
    let restored = codec
        .restore_prepared(snapshot.clone())
        .expect("the preparer's own partition is valid");
    assert_eq!(
        codec.snapshot_prepared(&restored).partition_subgraphs,
        snapshot.partition_subgraphs
    );
}

fn antijoin_inputs() -> (OperatorCall, PlanInput<'static>) {
    let anti = OperatorCall::Antijoin(AntijoinArguments {
        left: 0.into(),
        right: 1.into(),
        left_on: vec!["id".to_owned().into()],
        right_on: vec!["id".to_owned().into()],
    });
    let catalog = PlanInput::Catalog {
        input: 0.into(),
        relation: Relation::SyntaxTree,
        slot: 0.into(),
    };
    (anti, catalog)
}
