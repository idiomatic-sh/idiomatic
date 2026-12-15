//! A kernel invocation publishes through the result slot of the same borrowed worker.
use super::types::{Evaluation, KernelRun};
use crate::run::interface::FrameAccess as _;
use crate::{NodeTable, test_probes, test_streams};
use std::cell::OnceCell;

#[test]
fn kernel_run_roundtrip_preserves_driver_and_selected_result() {
    let mut work = test_probes::paired(
        &vec![(test_streams::all_selected(), vec![test_streams::relation()])],
        2,
    );
    let frame_slots = [const { OnceCell::new() }; 2];
    let (driver, buffers) = work.worker.split_frame();
    let mut run = KernelRun::from(Evaluation {
        driver,
        program: &work.plan,
        node: work.node,
        buffers,
        inputs: &mut work.input,
        resources: &mut work.context,
        excluded: Some(&[]),
        frame_slots: &frame_slots,
        primary_reader: None,
        rows_in: 0_u64.into(),
        output: NodeTable::Absent,
    });
    assert!(std::ptr::eq(run.as_ref().program, &raw const work.plan));
    run.as_mut().rows_in = 2_u64.into();
    run.as_mut().output = NodeTable::Empty;
    let returned = Evaluation::from(run);
    assert!(std::ptr::eq(returned.driver, driver));
    assert!(matches!(returned.output, NodeTable::Empty));
    assert_eq!(
        (u64::from(returned.rows_in), returned.excluded),
        (2, Some([].as_slice()))
    );
}
