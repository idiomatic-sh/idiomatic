//! Small boundary inputs skip restriction and remain available for ordinary selection.
use crate::kernels::concepts::execute::schema::{KernelProgress, PairProbeState};
use crate::kernels::concepts::kernel_execution::interface::KernelExecutionServicePort;
use crate::kernels::concepts::kernel_projection::interface::KernelProjectionServicePort;
use crate::kernels::concepts::keyed::schema::PairProbePhase;
use crate::kernels::concepts::partition_binding::schema::PartitionEntry;

use crate::kernels::concepts::partner_probe::interface::PartnerProbeServicePort;
use crate::kernels::concepts::recipe::types::BoundOperation;
use crate::kernels::schema::SubgraphDescent;
use crate::kernels::service_test;
use crate::operands::types::NullKeyPolicy;

use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::{OperatorCall, OperatorName};
use crate::run::concepts::writer_store::interface::WriterStoreServicePort as _;
use crate::run::types::{NodeTable, TableHandle, WriterSlot};
use crate::steps::types::PlanNodeId;
use crate::test_tables::{Store, TestTable};
use instrumentation::Off;
use ryo_table::table::types::KeyReach;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as _;
use std::cell::OnceCell;

#[test]
fn select_over_open_readers() {
    let mut work = crate::test_operations::workload(OperatorName::Select, 3, Off).unwrap();
    let source = work.input.tables[0].clone();
    let nodes = [work.node];
    let slots = [const { OnceCell::new() }; 2];
    let mut frame = super::super::evaluation(&mut work, &slots);
    let owner = service_test::worker(ryo_symbols::factory::new(Off), Off);
    check(
        &mut super::super::super::factory::new(&owner, &mut frame),
        &source,
        &nodes,
    );
}

fn check<'scope, 'r>(
    service: &mut (
             impl KernelExecutionServicePort<'scope, 'r, Store = Store>
             + KernelProjectionServicePort<Store>
             + PartnerProbeServicePort<'r, Store, Off>
         ),
    source: &TestTable,
    nodes: &'r [PlanNodeId],
) {
    let frame = service.frame();
    let owner = frame.node;
    let node = &frame.program.as_ref()[owner];
    let step = node.binding.as_deref().unwrap();
    let OperatorCall::Select(args) = &node.call else {
        panic!("expected select")
    };
    let BoundOperation::Select(select) = &step.as_ref().data else {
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
    let entry = PartitionEntry {
        entry_id: owner,
        entry_node: node,
        entry_args: args,
        keyed_source: 0.into(),
        keyed_col: 0.into(),
        external_nodes: &[],
        subgraph_nodes: nodes,
    };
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
        Ok(None)
    );
    assert!(matches!(
        probe.phase,
        Some(PairProbePhase::Unwind { current: None })
    ));
    assert!(probe.stack.is_empty());
    assert_eq!(service.frame().rows_in, 3_u64.into());
    service.frame().node = u32::MAX.into();
    assert_eq!(
        service.finish_select_readers(select, args, &readers, [None; 2], [KeyReach::EveryPiece; 2]),
        Err(OperatorFault::NotRun)
    );
    assert!(matches!(service.frame().output, NodeTable::Absent));
    assert_eq!(service.frame().rows_in, 3_u64.into());
    service.frame().node = owner;
    let active = service.frame();
    let slot = active.buffers.store.ensure_output_slot(
        &mut active.buffers.scratch,
        WriterSlot::Output(owner),
        &node.shape,
    );
    assert_eq!(active.buffers.scratch.prepared.get(&owner), Some(&slot));
    assert_eq!(
        service.finish_select_readers(select, args, &readers, [None; 2], [KeyReach::EveryPiece; 2]),
        Ok(KernelProgress::Done)
    );
    let NodeTable::Materialized(TableHandle::Owned(rows)) = &service.frame().output else {
        panic!("select must publish rows")
    };
    assert_eq!(rows.rows_as_words(), source.rows_as_words());
}
