//! A kernel invocation publishes through the result slot of the same borrowed worker.
use super::types::KernelRun;
use crate::active_kernel::interface::ActiveKernelSessionServicePort as _;
use crate::kernels::types::Evaluation;
use crate::run::interface::RunServicePort;
use crate::run::types::TestFrame;
use crate::run::types::WriterSlot;
use crate::run_driver::interface::RunDriverServicePort;
use crate::steps::schema::NodeAddress;
use crate::test_tables::{Store, TestTable};
use crate::test_worker::{Context, Inputs, Work};
use crate::{operator_catalog::errors::OperatorFault, test_worker};
use crate::{run::types::NodeTable, test_probes, test_streams};
use instrumentation::Off;
use ryo_symbols::intern::interface::InternServicePort;
use ryo_tree::tree_read::interface::TreeReadServicePort;
use std::cell::OnceCell;

/// Prepare one physical output slot and lend its actual driver and frame to the kernel.
pub(super) fn prepared_frame<'a, T, W>(
    work: &'a mut Work<T, W, impl RunServicePort<Store>>,
    slots: &'a [OnceCell<TestTable>; 2],
) -> Evaluation<'a, impl RunDriverServicePort<Store> + 'a, Store, Inputs<T>, Context<W>>
where
    T: TreeReadServicePort,
    W: InternServicePort,
{
    let node = &work.plan.as_ref().nodes[NodeAddress::from(work.node).0];
    let TestFrame { driver, buffers } = work.worker.split_frame();
    let _slot = crate::run::concepts::writers::service_test::prepare(
        buffers,
        WriterSlot::Output(work.node),
        &node.shape,
    );
    Evaluation {
        driver,
        program: &work.plan,
        node: work.node,
        buffers,
        inputs: &mut work.input,
        resources: &mut work.context,
        excluded: None,
        frame_slots: slots,
        primary_reader: None,
        rows_in: 0_u64.into(),
        output: NodeTable::Absent,
    }
}

#[test]
fn kernel_run_roundtrip_preserves_driver_and_selected_result() {
    let mut work = test_probes::paired(
        &vec![(test_streams::all_selected(), vec![test_streams::relation()])],
        2,
    );
    let frame_slots = [const { OnceCell::new() }; 2];
    let TestFrame { driver, buffers } = work.worker.split_frame();
    let step = work.plan.as_ref().nodes[0].binding.as_ref().unwrap();
    let kernels = test_worker::kernels(crate::kernel_fixture::symbols(Off), Off);
    let original = std::ptr::from_ref(driver).cast::<()>();
    let mut run = KernelRun {
        program: &work.plan,
        node: u32::MAX.into(),
        excluded: Some(&[]),
        frame_slots: &frame_slots,
        rows_in: 0_u64.into(),
        output: NodeTable::Absent,
    };
    assert!(std::ptr::eq(run.program, &raw const work.plan));
    assert_eq!(run.excluded, Some([].as_slice()));
    run.rows_in = 2_u64.into();
    run.output = NodeTable::Empty;
    let outcome = crate::kernels::service_test::open(
        &kernels,
        driver,
        &mut work.input,
        &mut work.context,
        buffers,
        run,
    )
    .kernel(step);
    assert_eq!(outcome.answer, Err(OperatorFault::NotRun));
    let TestFrame {
        driver: returned, ..
    } = work.worker.split_frame();
    assert_eq!(std::ptr::from_ref(returned).cast::<()>(), original);
    assert!(matches!(outcome.output, NodeTable::Empty));
    assert_eq!(u64::from(outcome.rows_in), 2);
}
