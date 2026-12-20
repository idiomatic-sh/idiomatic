//! Small boundary inputs skip restriction and remain available for ordinary selection.
use crate::kernels::concepts::execute::schema::{
    ExecuteNodeDemand, KernelProgress, PairBuckets, PairProbeState, RestrictedTable,
    SubgraphDescent,
};
use crate::kernels::concepts::kernel_execution::interface::KernelExecutionServicePort;
use crate::kernels::concepts::kernel_projection::interface::{
    KernelProjectionServicePort, KernelProjectionSessionServicePort as _,
};
use crate::kernels::concepts::keyed::schema::{PairProbePhase, SelectProbe, SelectedKey};
use crate::kernels::concepts::partition_binding::schema::PartitionEntry;
use crate::operator_catalog::collections::operators::select::types::ProjectedColumn;

use crate::kernels::concepts::partner_probe::interface::PartnerProbeServicePort;
use crate::kernels::concepts::recipe::types::BoundOperation;
use crate::kernels::service_test;
use crate::operands::types::NullKeyPolicy;

use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::{OperatorCall, OperatorName};
use crate::prepare::types::BoundNode;
use crate::run::types::{NodeTable, TableHandle, WriterSlot};
use crate::steps::types::PlanNodeId;
use crate::test_tables::{Store, TestTable};
use instrumentation::Off;
use ryo_table::table::types::KeyReach;
use ryo_table::worker_tables::interface::WorkerTablesServicePort;
use std::cell::OnceCell;

#[test]
fn select_over_open_readers() {
    let mut work = crate::test_operations::workload(OperatorName::Select, 3, Off).unwrap();
    let source = work.input.tables[0].clone();
    let nodes = [work.node];
    let slots = [const { OnceCell::new() }; 2];
    let mut frame = super::super::evaluation(&mut work, &slots);
    let owner = service_test::worker(crate::kernel_fixture::symbols(Off), Off);
    check(
        &mut super::super::super::interface_test::open(&owner, &mut frame),
        &source,
        &nodes,
    );
}

fn check<'scope, 'r, E>(service: &mut E, source: &TestTable, nodes: &'r [PlanNodeId])
where
    E: KernelExecutionServicePort<'scope, 'r, Store = Store>
        + KernelProjectionServicePort<Store>
        + PartnerProbeServicePort<'r, Store, Off>,
{
    let frame = service.frame();
    let owner = frame.node;
    let node = &frame.program.as_ref()[owner];
    let entry = partition(owner, node, nodes);
    let args = entry.entry_args;
    let step = node.binding.as_deref().unwrap();
    let BoundOperation::Select(select) = &step.0.data else {
        panic!("expected a bound select")
    };
    let readers = [frame.buffers.store.read(source)];

    let boundary = || SubgraphDescent {
        target_id: owner,
        target_col: 0.into(),
        keys: frame.buffers.store.each_key(source, 0.into()),
        policy: NullKeyPolicy::SkipNull,
    };
    let invalid = boundary();
    let ready = boundary();
    let mut probe = PairProbeState {
        phase: None,
        stack: Vec::new(),
    };
    let missing = PartitionEntry {
        keyed_source: 1.into(),
        ..entry
    };
    assert_eq!(
        service.descend_partition_subgraph(&mut probe, invalid, missing),
        Err(OperatorFault::MissingInput)
    );
    assert!(probe.phase.is_none());
    assert_eq!(service.frame().rows_in, 0_u64.into());
    assert_eq!(
        service.descend_partition_subgraph(&mut probe, ready, entry),
        Ok(ExecuteNodeDemand::Ready)
    );
    assert!(matches!(
        probe.phase,
        Some(PairProbePhase::Unwind { current: None })
    ));
    assert!(probe.stack.is_empty());
    assert_eq!(service.frame().rows_in, 3_u64.into());
    service.frame().node = u32::MAX.into();
    assert_eq!(
        E::Session::from((service.projection_policy(), &readers)).finish_select_readers(
            select,
            args,
            PairBuckets([None; 2]),
            [KeyReach::EveryPiece; 2]
        ),
        Err(OperatorFault::NotRun)
    );
    assert!(matches!(service.frame().output, NodeTable::Absent));
    assert_eq!(service.frame().rows_in, 3_u64.into());
    service.frame().node = owner;
    let active = service.frame();
    let slot = crate::run::concepts::writers::service_test::prepare(
        active.buffers,
        WriterSlot::Output(owner),
        &node.shape,
    );
    assert_eq!(active.buffers.scratch.prepared.get(&owner), Some(&slot));
    assert_eq!(
        E::Session::from((service.projection_policy(), &readers)).finish_select_readers(
            select,
            args,
            PairBuckets([None; 2]),
            [KeyReach::EveryPiece; 2]
        ),
        Ok(KernelProgress::Done)
    );
    let NodeTable::Materialized(TableHandle::Owned(rows)) = &service.frame().output else {
        panic!("select must publish rows")
    };
    assert_eq!(rows.rows_as_words(), source.rows_as_words());
    check_restricted(service, &entry, source, &readers);
}

fn check_restricted<'scope, 'r, E>(
    service: &mut E,
    entry: &PartitionEntry<'_>,
    source: &TestTable,
    readers: &[<Store as WorkerTablesServicePort>::Reader<'_>],
) where
    E: KernelExecutionServicePort<'scope, 'r, Store = Store>
        + KernelProjectionServicePort<Store>
        + PartnerProbeServicePort<'r, Store, Off>,
{
    // Restrict the selection to node 1 and check the full row rather than its count.
    let shape = crate::test_operations::schema();
    let row = &[1, 0, 1, 0, 1, 0, 7, 1, 0, 1];
    let selected = TestTable::from_rows(&shape, &[row]);
    let [empty, valid] = [(); 2].map(|()| gather(entry, &service.frame().buffers.store, &selected));
    let handles = [OnceCell::new()];
    assert_eq!(
        E::Session::from((service.projection_policy(), &[]))
            .finish_restricted_select(empty, &handles),
        Err(OperatorFault::MissingInput)
    );
    assert_eq!(
        E::Session::from((service.projection_policy(), readers))
            .finish_restricted_select(valid, &handles),
        Ok(RestrictedTable::Present(TestTable::from_rows(
            &shape,
            &[row]
        )))
    );
    assert!(handles[0].get().is_none());

    assert_eq!(
        service.run_partition_entry_select(entry, &selected),
        Ok(RestrictedTable::Present(TestTable::from_rows(
            &shape,
            &[row]
        )))
    );
    let project = super::super::projection(&[&[3]]);
    let non_select = PartitionEntry {
        entry_node: &project.plan.as_ref()[project.node],
        ..*entry
    };
    assert_eq!(
        service.run_partition_entry_select(&non_select, &selected),
        Err(OperatorFault::WrongOperation)
    );
    // Temporary outputs must not replace the primary publication.
    let NodeTable::Materialized(TableHandle::Owned(published)) = &service.frame().output else {
        panic!("the primary selection lost its output")
    };
    assert_eq!(published, source);
}

fn partition<'a>(
    owner: PlanNodeId,
    node: &'a BoundNode,
    nodes: &'a [PlanNodeId],
) -> PartitionEntry<'a> {
    let OperatorCall::Select(args) = &node.call else {
        panic!("expected select")
    };
    PartitionEntry {
        entry_id: owner,
        entry_node: node,
        entry_args: args,
        keyed_source: 0.into(),
        keyed_col: 0.into(),
        external_nodes: &[],
        subgraph_nodes: nodes,
    }
}

fn gather<'a>(
    entry: &PartitionEntry<'a>,
    store: &Store,
    selected: &TestTable,
) -> SelectProbe<'a, Store> {
    SelectProbe {
        id: entry.entry_id,
        node: entry.entry_node,
        selection_key: SelectedKey {
            arguments: entry.entry_args,
            term: ProjectedColumn {
                source: entry.keyed_source,
                column: entry.keyed_col,
            },
        },
        keys: store.each_key(selected, entry.keyed_col),
    }
}
