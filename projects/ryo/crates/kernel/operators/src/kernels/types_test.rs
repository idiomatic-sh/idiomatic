//! A kernel invocation publishes through the result slot of the same borrowed worker.
use super::types::KernelRun;
use crate::kernels::concepts::active_kernel::interface::{
    ActiveKernelFactory, ActiveKernelServicePort as _,
};
use crate::run::interface::FrameAccess as _;
use crate::{NodeTable, test_probes, test_streams};
use crate::{OperatorFault, test_worker};
use instrumentation::Off;
use std::cell::OnceCell;

#[test]
fn kernel_run_roundtrip_preserves_driver_and_selected_result() {
    let mut work = test_probes::paired(
        &vec![(test_streams::all_selected(), vec![test_streams::relation()])],
        2,
    );
    let frame_slots = [const { OnceCell::new() }; 2];
    let (driver, buffers) = work.worker.split_frame();
    let step = work.plan.as_ref().nodes[0].binding.as_ref().unwrap();
    let kernels = test_worker::kernels(ryo_symbols::factory::new(Off), Off);
    let original = std::ptr::from_ref(driver).cast::<()>();
    let service = ActiveKernelFactory::new(&kernels, driver, &mut work.input, &mut work.context);
    let mut run = KernelRun {
        program: &work.plan,
        node: u32::MAX.into(),
        buffers,
        excluded: Some(&[]),
        frame_slots: &frame_slots,
        primary_reader: None,
        rows_in: 0_u64.into(),
        output: NodeTable::Absent,
    };
    assert!(std::ptr::eq(run.program, &raw const work.plan));
    assert_eq!(run.excluded, Some([].as_slice()));
    run.rows_in = 2_u64.into();
    run.output = NodeTable::Empty;
    let outcome = service.kernel(step, run);
    assert_eq!(outcome.answer, Err(OperatorFault::NotRun));
    let (returned, _) = work.worker.split_frame();
    assert_eq!(std::ptr::from_ref(returned).cast::<()>(), original);
    assert!(matches!(outcome.output, NodeTable::Empty));
    assert_eq!(u64::from(outcome.rows_in), 2);
}
