//! Small antijoin inputs fall back to an unrestricted unwind.
use crate::kernels::concepts::execute::schema::{AntiPhase, PairProbeState};
use crate::kernels::concepts::kernel_dispatch::interface::KernelDispatchServicePort;
use crate::kernels::concepts::kernel_execution::interface::KernelExecutionServicePort;
use crate::kernels::concepts::keyed::schema::PairProbePhase;
use crate::kernels::concepts::partner_descent::interface::PartnerDescentServicePort;
use crate::kernels::schema::PairDescent;
use crate::kernels::service_test;
use crate::operands::types::NullKeyPolicy;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::OperatorCall;
use crate::operator_catalog::types::OperatorName;

use crate::test_tables::{Store, TestTable};
use instrumentation::Off;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as _;
use std::cell::OnceCell;

#[test]
fn small_inputs_fall_back_to_unrestricted_unwind() {
    let mut work = crate::test_operations::workload(OperatorName::Antijoin, 3, Off).unwrap();
    let left = work.input.tables[0].clone();
    let slots = [const { OnceCell::new() }; 2];
    let mut frame = super::super::evaluation(&mut work, &slots);
    let owner = service_test::worker(ryo_symbols::factory::new(Off), Off);
    check(
        &mut super::super::super::factory::new(&owner, &mut frame),
        &left,
    );
}

fn check<'scope, 'r>(
    service: &mut (
             impl KernelExecutionServicePort<'scope, 'r, Store = Store>
             + KernelDispatchServicePort<'r, Store, Off>
             + PartnerDescentServicePort<'r, Store>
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
    assert_eq!(service.descend_pair_anti(&mut probe, valid, args), Ok(None));
    assert!(matches!(
        probe.phase,
        Some(PairProbePhase::Unwind { current: None })
    ));
    assert!(probe.stack.is_empty());
    let mut state = super::super::pending();
    assert_eq!(
        service.probe_one_anti(u32::MAX.into(), args, left, &mut state),
        Err(OperatorFault::MissingInput)
    );
    assert!(state.anti_phase.is_none());
    assert!(state.probe_span.is_none());
    assert_eq!(
        service.probe_one_anti(owner, args, left, &mut state),
        Ok(None)
    );
    assert!(matches!(
        state.anti_phase,
        Some(AntiPhase::Unwind { current: None })
    ));
}
