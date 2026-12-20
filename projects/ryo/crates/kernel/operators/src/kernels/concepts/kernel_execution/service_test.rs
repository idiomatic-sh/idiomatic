//! A step can publish only to the execution frame with a prepared output.
use super::interface::KernelExecutionServicePort;
use super::service::KernelExecutionService;
use crate::file_resources::interface::FileResourcesServicePort;
use crate::kernels::concepts::execute::schema::{KernelState, PrimaryCount};
use crate::kernels::concepts::keyed::schema::PendingAntiStack;
use crate::kernels::constants::ANTI_PROBE;
use crate::kernels::service_test;
use crate::kernels::types::Evaluation;
use crate::operator_catalog::errors::OperatorFault;
use crate::plan_inputs::interface::PlanInputsServicePort;
use crate::prepare::types::PlanInput;
use crate::run::interface::RunServicePort;
use crate::run::service_test::Calls;
use crate::run::types::TestFrame;
use crate::run::types::{NodeTable, TableHandle, WriterSlot};
use crate::run_driver::interface::RunDriverServicePort;
use crate::steps::types::PlanNodeId;
use crate::test_tables::{Store, TestTable};
use crate::test_worker::{self, Work};
use instrumentation::recording::{Recorder, RecordingError};
use instrumentation::{Instruments, Off, PointName};
use ryo_symbols::intern::interface::InternServicePort;
use ryo_tree::tree_read::interface::TreeReadServicePort;
use std::cell::OnceCell;

struct Probes(Recorder);

impl Probes {
    // Dropping a span start leaves OpenSpans. Only its originating recorder can close it.
    fn completed(&self) -> Option<u64> {
        match self.0.snapshot() {
            Err(RecordingError::OpenSpans) => None,
            Err(error) => panic!("invalid probe recording: {error:?}"),
            Ok(snapshot) => {
                let name: &'static str = PointName::from(ANTI_PROBE).into();
                Some(
                    snapshot
                        .threads
                        .get(&std::thread::current().id())
                        .and_then(|thread| thread.points.get(name))
                        .map_or(0, |point| point.calls),
                )
            }
        }
    }
}

fn projection(
    values: &[&[u64]],
) -> Work<impl TreeReadServicePort, impl InternServicePort, impl RunServicePort<Store>> {
    let (shape, project, _) = service_test::unary();
    test_worker::restore(
        crate::run_factory::empty_tree(),
        crate::kernel_fixture::symbols(Off),
        &project,
        [PlanInput::Relation(0.into())],
        std::slice::from_ref(&shape),
        vec![TestTable::from_rows(&shape, values)],
        Off,
    )
    .unwrap()
}

#[test]
fn execution_reports_to_the_selected_binding_even_when_the_worker_has_its_own_recorder() {
    let worker_kit = Recorder::default();
    let execution_kit = Recorder::default();
    let worker = service_test::worker(crate::kernel_fixture::symbols(Off), worker_kit.clone());
    let binding = super::factory::new(execution_kit.clone());
    let mut missing = projection(&[&[42]]);
    let slots = [const { OnceCell::new() }; 2];
    let mut frame = evaluation(&mut missing, &slots);
    let work = projection(&[&[9]]);
    let step = work.plan.as_ref()[work.node].binding.as_ref().unwrap();
    let session = KernelExecutionService::from((&binding, &worker, &mut frame));
    assert_eq!(session.execute(step), Err(OperatorFault::NotRun));
    let point = "ryo_operators::kernels::concepts::kernel_execution::service::execute";
    assert_eq!(execution_kit, Calls(point, 1));
    assert_eq!(worker_kit, Calls(point, 0));
}

#[test]
fn only_the_prepared_worker_publishes_its_rows() {
    let mut ready = projection(&[&[3], &[8], &[3]]);
    let mut missing = projection(&[&[42]]);
    let ready_slots = [const { OnceCell::new() }; 2];
    let mut first = evaluation(&mut ready, &ready_slots);
    let _slot = crate::run::concepts::writers::service_test::prepare(
        first.buffers,
        WriterSlot::Output(first.node),
        &first.program.as_ref()[first.node].shape,
    );
    let missing_slots = [const { OnceCell::new() }; 2];
    let mut second = evaluation(&mut missing, &missing_slots);
    let words = crate::kernel_fixture::symbols(Off);
    let owner = service_test::worker(words, Off);
    check(
        super::interface_test::open(&owner, &mut first),
        super::interface_test::open(&owner, &mut second),
    );
    let NodeTable::Materialized(TableHandle::Owned(rows)) = first.output else {
        panic!("the prepared worker must publish the selected rows")
    };
    assert_eq!(rows.rows_as_words(), [vec![3], vec![8]]);
    assert!(matches!(second.output, NodeTable::Absent));
}

fn check<'a, 'b, 'r, 's>(
    ready: impl KernelExecutionServicePort<'a, 'r>,
    missing: impl KernelExecutionServicePort<'b, 's>,
) {
    // Bind the same operation independently of either execution frame.
    let work = projection(&[&[9]]);
    let step = work.plan.as_ref()[work.node].binding.as_ref().unwrap();
    assert_eq!(ready.execute(step), Ok(()));
    assert_eq!(missing.execute(step), Err(OperatorFault::NotRun));
}

fn pending<'a, I>() -> KernelState<'a, Store, I>
where
    I: Instruments,
{
    KernelState {
        axis_plan: None,
        pair_ordinal: None,
        primary_counted: PrimaryCount::Pending,
        primary_bucket: None,
        probe_span: None,
        anti_phase: None,
        union_next: 0,
        anti_stack: PendingAntiStack(Vec::new()),
        pair_probe: None,
    }
}

fn evaluation<'a>(
    work: &'a mut Work<
        impl TreeReadServicePort,
        impl InternServicePort,
        impl RunServicePort<Store>,
    >,
    frame_slots: &'a [OnceCell<TestTable>; 2],
) -> Evaluation<
    'a,
    impl RunDriverServicePort<Store>,
    Store,
    impl PlanInputsServicePort<Store>,
    impl FileResourcesServicePort,
> {
    let TestFrame { driver, buffers } = work.worker.split_frame();
    Evaluation {
        driver,
        program: &work.plan,
        node: work.node,
        buffers,
        inputs: &mut work.input,
        resources: &mut work.context,
        excluded: None,
        frame_slots,
        primary_reader: None,
        rows_in: 0_u64.into(),
        output: NodeTable::Absent,
    }
}

// Retrying after rejecting a stale owner requires all reader slots to remain unused.
fn prepare_output<'a, 'r>(
    service: &mut impl KernelExecutionServicePort<'a, 'r, Store = Store>,
    owner: PlanNodeId,
) {
    let frame = service.frame();
    assert!(matches!(frame.output, NodeTable::Absent));
    assert!(frame.primary_reader.is_none());
    assert!(frame.frame_slots.iter().all(|slot| slot.get().is_none()));
    assert_eq!(frame.rows_in, 0_u64.into());
    frame.node = owner;
    let _slot = crate::run::concepts::writers::service_test::prepare(
        frame.buffers,
        WriterSlot::Output(owner),
        &frame.program.as_ref()[owner].shape,
    );
}

mod antijoin;
mod boundary;
mod dispatch;
mod inputs;
mod ordered;
mod pair;
mod probes;
mod rollback;
mod select;
mod union;
