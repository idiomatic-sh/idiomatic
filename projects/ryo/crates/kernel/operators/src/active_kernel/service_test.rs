//! Verify refused requests leave no output and complete both recorder spans.
use super::interface::{ActiveKernelServicePort, ActiveKernelSessionServicePort as _};
use crate::kernel_prepare::types::PreparedStep;
use crate::kernels::service_test;
use crate::kernels::types::KernelOutcome;
use crate::run::service_test::Calls;
use crate::run::types::TableHandle;
use crate::run::types::WriterSlot;
use ryo_replay::{Capture, OperationId, RecordingKit};
use std::path::Path;

use crate::operator_catalog::types::OperatorName;
use crate::run::interface::RunServicePort as _;
use crate::run::types::TestFrame;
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
    fn eq(&self, other: &ExpectedKernel) -> bool {
        self.answer == other.status
            && u64::from(self.rows_in) == other.visited
            && match (&self.output, &other.owned) {
                (NodeTable::Materialized(TableHandle::Owned(table)), Some(rows)) => {
                    table.rows_as_words() == *rows
                }
                (NodeTable::Absent, None) => true,
                _ => false,
            }
    }
}

fn check<W>(worker: &W)
where
    W: ActiveKernelServicePort<Kit = Recorder>,
{
    let point = "ryo_operators::active_kernel::service::kernel";
    assert_eq!(worker.observer(), &Calls(point, 0));
    let (shape, _, _) = service_test::unary();
    let rows = TestTable::from_rows(&shape, &[&[41], &[43], &[47]]);
    let success = W::Session::<'_, Store, _>::from((worker, move |step: &PreparedStep| {
        assert_eq!(OperatorName::from(step), OperatorName::Project);
        KernelOutcome::from((3_u64.into(), NodeTable::Materialized(rows)))
    }));
    let missing = W::Session::<'_, Store, _>::from((worker, |step: &PreparedStep| {
        assert_eq!(OperatorName::from(step), OperatorName::Project);
        KernelOutcome::from((7_u64.into(), NodeTable::Absent))
    }));
    let reference = crate::test_operations::workload(OperatorName::Project, 3, Off).unwrap();
    let step = Index::index(reference.plan.as_ref(), reference.node)
        .binding
        .as_ref()
        .unwrap();
    let projection = ExpectedKernel {
        status: Ok(()),
        visited: 3,
        owned: Some(vec![vec![41], vec![43], vec![47]]),
    };
    assert_eq!(success.kernel(step), projection);
    let refusal = ExpectedKernel {
        status: Err(OperatorFault::NotRun),
        visited: 7,
        owned: None,
    };
    assert_eq!(missing.kernel(step), refusal);
    assert_eq!(worker.observer(), &Calls(point, 2));
}

#[test]
fn selected_operations_preserve_publication_and_refusal_accounting() {
    let kit = Recorder::default();
    check(&super::factory::new(kit.clone()));
    let snapshot = kit.snapshot().unwrap();
    let points = &snapshot.threads[&std::thread::current().id()].points;
    assert_eq!(points.len(), 1);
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
        crate::run_factory::empty_tree(),
        crate::kernel_fixture::symbols(Off),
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
    let kernels = test_worker::kernels(crate::kernel_fixture::symbols(Off), kit.clone());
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

#[test]
fn active_span_leaves_the_component_dispatch_to_extend() {
    let capture = Capture::load(&Capture::manifest(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/kernels/extend"),
    ))
    .unwrap();
    let mut work = crate::test_operations::workload(OperatorName::Extend, 6, Off).unwrap();
    let node = Index::index(work.plan.as_ref(), work.node);
    let step = node.binding.as_ref().unwrap();
    let TestFrame { driver, buffers } = work.worker.split_frame();
    let _slot = crate::run::concepts::writers::service_test::prepare(
        buffers,
        WriterSlot::Output(work.node),
        &node.shape,
    );
    let frame_slots = [const { OnceCell::new() }; 2];
    let run = KernelRun {
        program: &work.plan,
        node: work.node,
        excluded: None,
        frame_slots: &frame_slots,
        rows_in: 0_u64.into(),
        output: NodeTable::Absent,
    };
    let recorder = RecordingKit::default();
    let worker = test_worker::kernels(crate::kernel_fixture::symbols(Off), recorder.component());
    let result = service_test::open(
        &worker,
        driver,
        &mut work.input,
        &mut work.context,
        buffers,
        run,
    )
    .kernel(step);
    assert_eq!(result.answer, Ok(()));
    let NodeTable::Materialized(TableHandle::Owned(table)) = result.output else {
        panic!("extend must publish its result");
    };
    assert_eq!(table.rows_as_words().len(), 6);
    recorder
        .verify_points(&capture, OperationId::new("item.extend"))
        .unwrap();
}
