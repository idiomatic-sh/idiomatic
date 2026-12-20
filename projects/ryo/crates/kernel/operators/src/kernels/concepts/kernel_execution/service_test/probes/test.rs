//! Small antijoin inputs fall back to an unrestricted unwind.
use crate::kernels::concepts::execute::schema::{
    AntiPhase, ExecuteNodeDemand, PairDescent, PairProbeOutcome, PairProbeState, PairUnwindStep,
    RestrictedTable,
};
use crate::kernels::concepts::kernel_dispatch::interface::KernelDispatchServicePort;
use crate::kernels::concepts::kernel_execution::interface::KernelExecutionServicePort;
use crate::kernels::concepts::keyed::schema::{PairProbePhase, PendingPairFrame};
use crate::kernels::concepts::partner_descent::interface::PartnerDescentServicePort;
use crate::kernels::concepts::partner_probe::interface::PartnerProbeServicePort;
use crate::kernels::service_test;
use crate::operands::types::NullKeyPolicy;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::OperatorCall;
use crate::operator_catalog::types::OperatorName;

use crate::operator_catalog::types::AntijoinArguments;
use crate::prepare::types::BoundNode;
use crate::steps::types::PlanNodeId;
use crate::test_tables::{Store, TestTable};
use instrumentation::Off;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as _;
use std::cell::OnceCell;

#[test]
fn small_inputs_fall_back_to_unrestricted_unwind() {
    let mut work = crate::test_operations::workload(OperatorName::Antijoin, 3, Off).unwrap();
    // The fallback reads the provider, independently of the table passed to an owned unwind.
    let right_shape = work.input.tables[1].shape().clone();
    work.input.tables[1] = TestTable::from_rows(&right_shape, &[&[8, 0, 1, 8, 0, 0, 7, 0, 0, 8]]);
    let left = work.input.tables[0].clone();
    let slots = [const { OnceCell::new() }; 2];
    let mut frame = super::super::evaluation(&mut work, &slots);
    let owner = service_test::worker(crate::kernel_fixture::symbols(Off), Off);
    check(
        &mut super::super::super::interface_test::open(&owner, &mut frame),
        &left,
    );
}

fn check<'scope, 'r>(
    service: &mut (
             impl KernelExecutionServicePort<'scope, 'r, Store = Store>
             + KernelDispatchServicePort<'r, Store, Off>
             + PartnerDescentServicePort<'r, Store>
             + PartnerProbeServicePort<'r, Store, Off>
         ),
    left: &TestTable,
) {
    let frame = service.frame();
    let node = &frame.program.as_ref()[frame.node];

    let OperatorCall::Antijoin(args) = &node.call else {
        panic!("expected antijoin")
    };
    let owner = frame.node;
    let descent = |target_id| PairDescent {
        target_id,
        target_node: node,
        target_col: 0.into(),
        keys: frame.buffers.store.each_key(left, 0.into()),
        policy: NullKeyPolicy::KeepNull,
    };
    let invalid = descent(u32::MAX.into());
    let valid = descent(owner);
    let mut probe = PairProbeState {
        phase: None,
        stack: Vec::new(),
    };
    assert_eq!(
        service.descend_pair_anti(&mut probe, invalid, args),
        Err(OperatorFault::NotRun)
    );
    assert!(probe.phase.is_none());
    assert_eq!(service.frame().rows_in, 0_u64.into());
    assert_eq!(
        service.descend_pair_anti(&mut probe, valid, args),
        Ok(ExecuteNodeDemand::Ready)
    );
    assert_unrestricted_unwind(&probe);
    let mut state = super::super::pending();
    assert_eq!(
        service.probe_one_anti(u32::MAX.into(), args, left, &mut state),
        Err(OperatorFault::MissingInput)
    );
    assert!(state.anti_phase.is_none());
    assert!(state.probe_span.is_none());
    assert_eq!(
        service.probe_one_anti(owner, args, left, &mut state),
        Ok(ExecuteNodeDemand::Ready)
    );
    assert!(matches!(
        state.anti_phase,
        Some(AntiPhase::Unwind { current: None })
    ));

    // An invalid owner cannot provide the fallback right input.
    check_unwind(service, owner, node, args, &mut probe);
}

fn check_unwind<'scope, 'r>(
    service: &mut (
             impl KernelExecutionServicePort<'scope, 'r, Store = Store>
             + PartnerDescentServicePort<'r, Store>
             + PartnerProbeServicePort<'r, Store, Off>
         ),
    owner: PlanNodeId,
    node: &'r BoundNode,
    args: &'r AntijoinArguments,
    probe: &mut PairProbeState<'r, Store>,
) {
    let [first, second, third] = [3, 7, 8].map(|key| [key, 0, 1, key, 0, 0, 7, 0, 0, key]);
    let filtered = || TestTable::from_rows(&node.source_shapes[0], &[&first, &second, &third]);
    let right = || TestTable::from_rows(&node.source_shapes[1], &[&second]);
    let shape = crate::test_operations::schema();
    let expected = || TestTable::from_rows(&shape, &[&first, &third]);
    assert_eq!(
        service.unwind_pair_anti(
            u32::MAX.into(),
            node,
            args,
            filtered(),
            RestrictedTable::Absent
        ),
        Err(OperatorFault::NotRun)
    );
    assert_eq!(
        service.unwind_pair_anti(owner, node, args, filtered(), RestrictedTable::Absent),
        Ok(TestTable::from_rows(&shape, &[&first, &second]))
    );
    assert_eq!(
        service.unwind_pair_anti(
            owner,
            node,
            args,
            filtered(),
            RestrictedTable::Present(right())
        ),
        Ok(expected())
    );
    let entry = |id| PendingPairFrame::Anti {
        id,
        node,
        args,
        filtered_left: filtered(),
    };
    probe.stack.push(entry(u32::MAX.into()));
    assert_eq!(
        service.unwind_one_pair_frame(probe, RestrictedTable::Absent),
        Err(OperatorFault::NotRun)
    );
    assert_eq!(probe.stack.len(), 1);
    assert_eq!(
        service.advance_pair_probe(probe),
        Err(OperatorFault::NotRun)
    );
    assert_eq!(probe.stack.len(), 1);
    probe.stack.clear();
    probe.stack.push(entry(owner));
    assert_eq!(
        service.unwind_one_pair_frame(probe, RestrictedTable::Present(right())),
        Ok(PairUnwindStep::Continue)
    );
    assert!(probe.stack.is_empty());
    assert_eq!(
        service.advance_pair_probe(probe),
        Ok(PairProbeOutcome::Restricted(expected()))
    );
    assert!(probe.phase.is_none());
    assert_eq!(
        service.advance_pair_probe(probe),
        Ok(PairProbeOutcome::Fallback)
    );
}

fn assert_unrestricted_unwind(probe: &PairProbeState<'_, Store>) {
    assert!(matches!(
        probe.phase,
        Some(PairProbePhase::Unwind { current: None })
    ));
    assert!(probe.stack.is_empty());
}
