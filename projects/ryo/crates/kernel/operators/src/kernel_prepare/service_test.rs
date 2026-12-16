//! Preparation and execution must select the same worker.
use crate::active_kernel::interface::ActiveKernelServicePort as _;
use crate::kernels::concepts::recipe::types::{BoundOperation, RecipeScope};
use crate::kernels::interface::KernelsServicePort;
use crate::kernels::types::KernelRun;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::OperatorName;
use crate::run::concepts::writer_store::interface::{
    WriterSessionServicePort as _, WriterStoreServicePort,
};
use crate::run::interface::RunServicePort as _;
use crate::run::types::TestFrame;
use crate::run::types::WriterSlot;
use crate::run::types::{NodeTable, TableHandle};
use crate::test_tables::Store;
use instrumentation::Off;
use instrumentation::recording::Recorder;
use std::cell::OnceCell;
use std::ops::Index;
mod selection;

#[test]
fn replacement_handles_both_binding_and_dispatch() {
    let primary = Recorder::default();
    let selected = Recorder::default();
    let router = Recorder::default();
    let first = crate::test_worker::kernels(ryo_symbols::factory::new(Off), primary.clone());
    let second = crate::test_worker::kernels(ryo_symbols::factory::new(Off), selected.clone());
    check(&super::factory::new(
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
    let binding = &visits["ryo_operators::kernel_prepare::service::prepare_for_run"];
    assert_eq!(binding.outcomes["Failed"], 1);
    assert_eq!(binding.outcomes["Succeeded"], 1);
    assert!(primary.snapshot().expect("idle worker").threads.is_empty());
    let snapshot = selected.snapshot().expect("all operations finished");
    let points = &snapshot.threads[&std::thread::current().id()].points;
    // Explicit invalid and valid schemas, then one cache miss using the program schema.
    assert_eq!(points["operators.prepare.project"].calls, 3);
    assert_eq!(
        points["ryo_operators::active_kernel::service::kernel"].calls,
        2
    );
    assert_eq!(
        points["ryo_operators::kernels::concepts::kernel_execution::service::execute"].calls,
        2
    );
}

#[test]
fn unselected_project_uses_the_primary_worker_through_publication() {
    let primary = Recorder::default();
    let replacement = Recorder::default();
    let router = Recorder::default();
    check(&super::factory::new(
        crate::test_worker::kernels(ryo_symbols::factory::new(Off), primary.clone()),
        OperatorName::Rows,
        crate::test_worker::kernels(ryo_symbols::factory::new(Off), replacement.clone()),
        router.clone(),
    ));
    let snapshot = primary.snapshot().expect("primary dispatch completed");
    let points = &snapshot.threads[&std::thread::current().id()].points;
    // Explicit invalid and valid schemas, then one cache miss using the program schema.
    assert_eq!(points["operators.prepare.project"].calls, 3);
    assert_eq!(
        points["ryo_operators::active_kernel::service::kernel"].calls,
        2
    );
    assert!(
        replacement
            .snapshot()
            .expect("idle replacement")
            .threads
            .is_empty()
    );
    let report = router.snapshot().expect("routing completed");
    let dispatch = &report.threads[&std::thread::current().id()].points["ryo_operators::kernel_prepare::service::kernel"];
    assert_eq!(dispatch.outcomes["Failed"], 1);
    assert_eq!(dispatch.outcomes["Succeeded"], 1);
}

fn check(service: &impl KernelsServicePort<Store>) {
    let mut work =
        crate::test_operations::workload(OperatorName::Project, 3, Off).expect("project");
    let shape = &Index::index(work.plan.as_ref(), work.node).source_shapes[0];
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
    assert_eq!(step.as_ref().scope, RecipeScope::Graph);
    let BoundOperation::Columns(columns) = &step.as_ref().data else {
        panic!("projection needs source ordinals")
    };
    assert_eq!(
        columns.iter().copied().map(u32::from).collect::<Vec<_>>(),
        [3, 0]
    );
    assert_eq!(
        service
            .prepare_for_run(
                &work.plan,
                u32::MAX.into(),
                &[],
                &mut work.context.dictionary
            )
            .map(|prepared| OperatorName::from(&prepared)),
        Err(OperatorFault::NotRun)
    );
    assert_eq!(
        service
            .prepare_for_run(&work.plan, work.node, &[], &mut work.context.dictionary)
            .map(|prepared| OperatorName::from(&prepared)),
        Ok(OperatorName::Project)
    );
    let slots = [const { OnceCell::new() }; 2];
    let TestFrame { driver, buffers } = work.worker.split_frame();
    let missing = KernelRun {
        program: &work.plan,
        node: u32::MAX.into(),
        excluded: None,
        frame_slots: &slots,
        rows_in: 0_u64.into(),
        output: NodeTable::Absent,
    };
    let refused = crate::kernels::service_test::open(
        service,
        driver,
        &mut work.input,
        &mut work.context,
        buffers,
        missing,
    )
    .kernel(&step);
    assert_eq!(u64::from(refused.rows_in), 0);
    assert_eq!(refused.answer, Err(OperatorFault::NotRun));
    assert!(matches!(refused.output, NodeTable::Absent));
    let output = &Index::index(work.plan.as_ref(), work.node).shape;
    let _slot = <Store as WriterStoreServicePort>::Session::from((
        &mut buffers.store,
        &mut buffers.scratch,
    ))
    .ensure_output_slot(WriterSlot::Output(work.node), output);
    let ready = KernelRun {
        program: &work.plan,
        node: work.node,
        excluded: None,
        frame_slots: &slots,
        rows_in: 0_u64.into(),
        output: NodeTable::Absent,
    };
    let result = crate::kernels::service_test::open(
        service,
        driver,
        &mut work.input,
        &mut work.context,
        buffers,
        ready,
    )
    .kernel(&step);
    assert_eq!(u64::from(result.rows_in), 3);
    assert_eq!(result.answer, Ok(()));
    let NodeTable::Materialized(TableHandle::Owned(rows)) = result.output else {
        panic!("the selected projection must publish its own table")
    };
    assert_eq!(rows.rows_as_words(), [vec![0, 0], vec![0, 1], vec![1, 2]]);
}
mod shape;
