//! Verify refused requests leave no output and complete both recorder spans.
use super::interface::ActiveKernelServicePort;
use crate::active_kernel;
use crate::kernels::service_test;
use crate::run::interface::RunServicePort as _;
use crate::run::types::TestFrame;
use crate::test_tables::{Store, TestTable};
use crate::{
    kernels::types::KernelRun, kernels::types::PreparedStep,
    operator_catalog::errors::OperatorFault, prepare::types::PlanInput, run::types::NodeTable,
    test_worker,
};
use instrumentation::Off;
use instrumentation::recording::Recorder;
use std::cell::OnceCell;

fn check<'a>(
    service: impl ActiveKernelServicePort<'a, Store>,
    step: &PreparedStep,
    run: KernelRun<'a, Store>,
    expected: OperatorFault,
) {
    let refused = service.kernel(step, run);
    assert_eq!(refused.answer, Err(expected));
    assert!(matches!(refused.output, NodeTable::Absent));
}

#[test]
fn kernel_refuses_a_step_it_did_not_prepare() {
    let (shape, project, union) = service_test::unary();
    let sources = [PlanInput::Relation(0.into())];
    let both = [sources[0], sources[0]];
    let input = TestTable::from_rows(&shape, &[&[41]]);
    let mut work = test_worker::restore_graph(
        crate::builder::empty_tree(),
        ryo_symbols::factory::new(Off),
        &[(&project, &sources), (&union, &both)],
        &[shape],
        vec![input],
        Off,
    )
    .unwrap();
    let step = work.plan.as_ref().nodes[0].binding.as_ref().unwrap();
    let frame_slots = [const { OnceCell::new() }; 2];
    let TestFrame { driver, buffers } = work.worker.split_frame();
    let kit = Recorder::default();
    let kernels = test_worker::kernels(ryo_symbols::factory::new(Off), kit.clone());
    for (node, expected) in [
        (work.node, OperatorFault::WrongOperation),
        (u32::MAX.into(), OperatorFault::NotRun),
        (0.into(), OperatorFault::NotRun),
    ] {
        let run = KernelRun {
            program: &work.plan,
            node,
            buffers,
            excluded: None,
            frame_slots: &frame_slots,
            primary_reader: None,
            rows_in: 0_u64.into(),
            output: NodeTable::Absent,
        };
        check(
            active_kernel::factory::new(&kernels, driver, &mut work.input, &mut work.context),
            step,
            run,
            expected,
        );
    }
    let snapshot = kit.snapshot().expect("all refused dispatches closed");
    let points = &snapshot.threads[&std::thread::current().id()].points;
    assert_eq!(points.len(), 2);
    let active = &points["ryo_operators::active_kernel::service::kernel"];
    assert_eq!(active.calls, 3);
    assert_eq!(active.outcomes["Failed"], 3);
    let dispatch = &points["ryo_operators::kernels::concepts::kernel_execution::service::execute"];
    assert_eq!(dispatch.calls, 3);
    assert_eq!(dispatch.outcomes["Failed"], 3);
}
