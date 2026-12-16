//! Verify refused requests leave no output and complete both recorder spans.
use super::interface::ActiveKernelServicePort;
use crate::kernels::service_test;
use crate::kernels::types::KernelOutcome;
use crate::run::types::TableHandle;

use crate::operator_catalog::types::OperatorName;
use crate::run::concepts::writer_store::interface::WriterStoreServicePort as _;
use crate::run::interface::RunServicePort as _;
use crate::run::types::TestFrame;
use crate::run::types::WriterSlot;
use crate::test_tables::{Store, TestTable};
use crate::{
    kernels::types::KernelRun, operator_catalog::errors::OperatorFault, prepare::types::PlanInput,
    run::types::NodeTable, test_worker,
};
use instrumentation::Off;
use instrumentation::recording::Recorder;
use std::cell::OnceCell;
use std::ops::Index;

/// Compare the complete publication with the rows and disposition promised by the step.
#[derive(Debug)]
struct ExpectedKernel {
    status: Result<(), OperatorFault>,
    visited: u64,
    owned: Option<Vec<Vec<u64>>>,
}

impl PartialEq<ExpectedKernel> for KernelOutcome<TestTable> {
    fn eq(&self, expected: &ExpectedKernel) -> bool {
        self.answer == expected.status
            && u64::from(self.rows_in) == expected.visited
            && match (&self.output, &expected.owned) {
                (NodeTable::Materialized(TableHandle::Owned(table)), Some(rows)) => {
                    table.rows_as_words() == *rows
                }
                (NodeTable::Absent, None) => true,
                _ => false,
            }
    }
}

fn check<'a>(
    success: impl ActiveKernelServicePort<'a, Store>,
    missing: impl ActiveKernelServicePort<'a, Store>,
) {
    let reference = crate::test_operations::workload(OperatorName::Project, 3, Off).unwrap();
    let step = Index::index(reference.plan.as_ref(), reference.node)
        .binding
        .as_ref()
        .unwrap();
    let projection = ExpectedKernel {
        status: Ok(()),
        visited: 3,
        owned: Some(vec![vec![0, 0], vec![0, 1], vec![1, 2]]),
    };
    assert_eq!(success.kernel(step), projection);
    let refusal = ExpectedKernel {
        status: Err(OperatorFault::NotRun),
        visited: 0,
        owned: None,
    };
    assert_eq!(missing.kernel(step), refusal);
}

#[test]
fn selected_worker_runs_the_projection_and_rejects_a_missing_node() {
    let mut ready = crate::test_operations::workload(OperatorName::Project, 3, Off).unwrap();
    let mut missing = crate::test_operations::workload(OperatorName::Project, 3, Off).unwrap();
    let bound = Index::index(ready.plan.as_ref(), ready.node);
    let TestFrame { driver, buffers } = ready.worker.split_frame();
    let _slot = buffers.store.ensure_output_slot(
        &mut buffers.scratch,
        WriterSlot::Output(ready.node),
        &bound.shape,
    );
    let slots = [const { OnceCell::new() }; 2];
    let frame = KernelRun {
        program: &ready.plan,
        node: ready.node,
        excluded: None,
        frame_slots: &slots,
        rows_in: 0_u64.into(),
        output: NodeTable::Absent,
    };
    let other = missing.worker.split_frame();
    let empty = [const { OnceCell::new() }; 2];
    let refused = KernelRun {
        program: &missing.plan,
        node: u32::MAX.into(),
        excluded: None,
        frame_slots: &empty,
        rows_in: 0_u64.into(),
        output: NodeTable::Absent,
    };
    let kit = Recorder::default();
    let worker = test_worker::kernels(ryo_symbols::factory::new(Off), Off);
    let selected = service_test::open(
        &worker,
        driver,
        &mut ready.input,
        &mut ready.context,
        buffers,
        frame,
    );
    let absent = service_test::open(
        &worker,
        other.driver,
        &mut missing.input,
        &mut missing.context,
        other.buffers,
        refused,
    );
    check(
        super::factory::new::<Store, _, _>(&kit, move |request| selected.kernel(request)),
        super::factory::new::<Store, _, _>(&kit, move |request| absent.kernel(request)),
    );
    let snapshot = kit.snapshot().unwrap();
    let points = &snapshot.threads[&std::thread::current().id()].points;
    let active = &points["ryo_operators::active_kernel::service::kernel"];
    assert_eq!(active.calls, 2);
    assert_eq!(active.outcomes["Succeeded"], 1);
    assert_eq!(active.outcomes["Failed"], 1);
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
            excluded: None,
            frame_slots: &frame_slots,
            rows_in: 0_u64.into(),
            output: NodeTable::Absent,
        };
        let refused = service_test::open(
            &kernels,
            driver,
            &mut work.input,
            &mut work.context,
            buffers,
            run,
        )
        .kernel(step);
        assert_eq!(refused.answer, Err(expected));
        assert!(matches!(refused.output, NodeTable::Absent));
        assert_eq!(u64::from(refused.rows_in), 0);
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
