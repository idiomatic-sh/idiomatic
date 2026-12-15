//! Preparation and execution must select the same worker.
mod selection;
use crate::kernels::interface::KernelsServicePort;
use crate::kernels::types::{Evaluation, KernelRun};
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::OperatorName;
use crate::run::concepts::writers::service as writers;
use crate::run::interface::FrameAccess as _;
use crate::run::types::NodeTable;
use crate::run::types::WriterSlot;
use crate::test_tables::Store;
use instrumentation::Off;
use instrumentation::recording::Recorder;
use std::cell::OnceCell;

#[test]
fn replacement_handles_both_binding_and_dispatch() {
    let primary = Recorder::default();
    let selected = Recorder::default();
    let router = Recorder::default();
    let first = crate::test_worker::kernels(ryo_symbols::factory::new(Off), primary.clone());
    let second = crate::test_worker::kernels(ryo_symbols::factory::new(Off), selected.clone());
    check(&super::factory::new::<Store, _, _>(
        first,
        OperatorName::Project,
        second,
        router.clone(),
    ));
    let report = router.snapshot().expect("routing completed");
    let visits = &report.threads[&std::thread::current().id()].points;
    assert_eq!(
        visits["ryo_operators::kernel_prepare::service::prepare"].calls,
        2
    );
    assert_eq!(
        visits["ryo_operators::kernel_prepare::service::kernel"].calls,
        2
    );
    assert!(primary.snapshot().expect("idle worker").threads.is_empty());
    let snapshot = selected.snapshot().expect("all operations finished");
    let points = &snapshot.threads[&std::thread::current().id()].points;
    assert_eq!(points["operators.prepare.project"].calls, 2);
    assert_eq!(points["ryo_operators::kernels::service::kernel"].calls, 2);
}

fn check(service: &impl KernelsServicePort<Store>) {
    let mut work =
        crate::test_operations::workload(OperatorName::Project, 1, Off).expect("project");
    let shape = &crate::prepare::service::bound_node(&work.plan, work.node).source_shapes[0];
    assert!(matches!(
        service.prepare(
            &work.plan,
            work.node,
            &[],
            &[],
            &mut work.context.dictionary
        ),
        Err(OperatorFault::MissingInput)
    ));
    let step = service
        .prepare(
            &work.plan,
            work.node,
            &[shape],
            &[],
            &mut work.context.dictionary,
        )
        .expect("bound projection");
    assert_eq!(step.as_ref().name, OperatorName::Project);
    let slots = [const { OnceCell::new() }; 2];
    let (driver, buffers) = work.worker.split_frame();
    let mut run = KernelRun::from(Evaluation {
        driver,
        program: &work.plan,
        node: u32::MAX.into(),
        buffers,
        inputs: &mut work.input,
        resources: &mut work.context,
        excluded: None,
        frame_slots: &slots,
        primary_reader: None,
        rows_in: 0_u64.into(),
        output: NodeTable::Absent,
    });
    assert_eq!(service.kernel(&step, &mut run), Err(OperatorFault::NotRun));
    assert!(matches!(run.as_ref().output, NodeTable::Absent));
    let frame = run.as_mut();
    frame.node = work.node;
    let output = &crate::prepare::service::bound_node(frame.program, frame.node).shape;
    let _slot = writers::ensure_output_slot(
        &mut frame.buffers.store,
        &mut frame.buffers.scratch,
        WriterSlot::Output(frame.node),
        output,
    );
    assert_eq!(service.kernel(&step, &mut run), Ok(()));
    assert!(matches!(run.as_ref().output, NodeTable::Materialized(_)));
}
