//! A failed set write and its retry retain the selected worker and observer.
use super::super::super::interface::OrderedSetsBindingServicePort;
use crate::builder;
use crate::file_resources::interface::FileResourcesServicePort;
use crate::kernel_prepare::interface::KernelPrepareServicePort as _;
use crate::kernel_prepare::types::PreparedStep;
use crate::kernels::concepts::ordered_sets::interface::OrderedSetsServicePort as _;
use crate::kernels::types::Evaluation;
use crate::observation::interface::ObservationServicePort;
use crate::operator_catalog::collections::operators::base::types::BaseWriter;
use crate::operator_catalog::collections::operators::rows::types::RowsWriter;
use crate::operator_catalog::collections::operators::union::types::UnionWriter;
use crate::operator_catalog::concepts::output_binding::interface::OutputBindingServicePort;
use crate::operator_catalog::concepts::output_binding::interface::OutputPolicies;
use crate::operator_catalog::concepts::output_binding::interface_test as outputs;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::OperatorName;
use crate::plan_inputs::interface::PlanInputsServicePort;
use crate::run::concepts::writer_store::interface::{
    WriterSessionServicePort as _, WriterStoreServicePort,
};
use crate::run::interface::RunServicePort as _;
use crate::run::service_test::{Calls, ScanRecorder};
use crate::run::types::TestFrame;
use crate::run::types::{NodeTable, TableHandle, WriterSlot};
use crate::test_operations;
use crate::test_tables::Store;
use instrumentation::Off;
use instrumentation::recording::Recorder;
use std::cell::OnceCell;

#[test]
fn binding_retries_on_the_same_frame() {
    let mut work = test_operations::workload(OperatorName::Rows, 4, Off).expect("literal workload");
    let worker = crate::test_kernels::worker(ryo_symbols::factory::new(Off), Off);
    let step = worker
        .prepare(
            &work.plan,
            work.node,
            &[],
            &[],
            &mut work.context.dictionary,
        )
        .expect("bound literal rows");
    let TestFrame { driver, buffers } = work.worker.split_frame();
    let mut frame = Evaluation {
        driver,
        program: &work.plan,
        node: work.node,
        buffers,
        inputs: &mut work.input,
        resources: &mut work.context,
        excluded: None,
        frame_slots: &[const { OnceCell::new() }; 2],
        primary_reader: None,
        rows_in: 0_u64.into(),
        output: NodeTable::Absent,
    };
    let events = Recorder::default();
    let writes = Recorder::default();
    check(
        &super::super::super::factory::new(
            ScanRecorder {
                scope: "ordered sets",
                events: events.clone(),
            },
            builder::paired_columns(Off),
            crate::run::concepts::writers::factory::new(Off),
            crate::operator_catalog::concepts::output_binding::factory::new(
                writes.clone(),
                BaseWriter::default(),
                RowsWriter::default(),
                UnionWriter::default(),
            ),
        ),
        &mut frame,
        &step,
    );
    let NodeTable::Materialized(TableHandle::Owned(table)) = frame.output else {
        panic!("missing literal output")
    };
    assert_eq!(table.rows_as_words(), [[1], [2], [3], [4]]);
    let output = writes.snapshot().expect("writer recorded");
    let write_points = &output.threads[&std::thread::current().id()].points;
    let snapshot = events.snapshot().expect("completed bindings");
    let points = &snapshot.threads[&std::thread::current().id()].points;
    let rows = "ryo_operators::operator_catalog::collections::operators::rows::item::run";
    assert_eq!(write_points[rows].calls, 1);
    assert!(!points.contains_key(rows));
    assert_eq!(
        points["ryo_operators::kernels::concepts::ordered_sets_binding::service::bind_sets"].calls,
        2
    );
}

fn check<B, D, P, R>(service: &B, frame: &mut Evaluation<'_, D, Store, P, R>, step: &PreparedStep)
where
    B: OrderedSetsBindingServicePort + ObservationServicePort<Kit = ScanRecorder> + Clone + Sync,
    P: PlanInputsServicePort<Store>,
    R: FileResourcesServicePort,
{
    assert_eq!(service.operation_observer().scope, "ordered sets");
    assert_eq!(
        B::Session::from((service.set_policy(), &mut *frame)).rows(step),
        Err(OperatorFault::NotRun)
    );
    assert!(matches!(frame.output, NodeTable::Absent));
    let node = &frame.program.as_ref()[frame.node];
    let _slot = <Store as WriterStoreServicePort>::Session::from((
        &mut frame.buffers.store,
        &mut frame.buffers.scratch,
    ))
    .ensure_output_slot(WriterSlot::Output(frame.node), &node.shape);
    // A writer can accept the literal batch while declining to emit any rows.
    let refusing = super::super::super::factory::new(
        Off,
        builder::paired_columns(Off),
        crate::run::concepts::writers::factory::new(Off),
        outputs::refusing(service),
    );
    assert_eq!(write_batch(&refusing, frame, step), Ok(()));
    assert!(matches!(frame.output, NodeTable::Empty));
    assert_eq!(
        B::Session::from((service.set_policy(), &mut *frame)).rows(step),
        Ok(())
    );
}

fn write_batch<B, D, P, R>(
    binding: &B,
    frame: &mut Evaluation<'_, D, Store, P, R>,
    step: &PreparedStep,
) -> Result<(), OperatorFault>
where
    B: OrderedSetsBindingServicePort,
    P: PlanInputsServicePort<Store>,
    R: FileResourcesServicePort,
{
    B::Session::from((binding.set_policy(), frame)).rows(step)
}

/// Exercise the same recovery contract with separately selected binding and output observers.
#[test]
fn binding_and_publication_use_their_own_observers() {
    let mut work = test_operations::workload(OperatorName::Rows, 4, Off).unwrap();
    let worker = crate::test_kernels::worker(ryo_symbols::factory::new(Off), Off);
    let step = worker
        .prepare(
            &work.plan,
            work.node,
            &[],
            &[],
            &mut work.context.dictionary,
        )
        .unwrap();
    let slots = [const { OnceCell::new() }; 2];
    let mut frame = super::super::prepared_frame(&mut work, &slots);
    let mark = frame.buffers.scratch.temporaries.len();
    check_worker(
        &super::super::super::factory::new(
            ScanRecorder {
                scope: "binding",
                events: Recorder::default(),
            },
            builder::paired_columns(Off),
            crate::run::concepts::writers::factory::new(Off),
            crate::operator_catalog::concepts::output_binding::factory::new(
                ScanRecorder {
                    scope: "publication",
                    events: Recorder::default(),
                },
                BaseWriter::default(),
                RowsWriter::default(),
                UnionWriter::default(),
            ),
        ),
        &mut frame,
        &step,
    );
    let NodeTable::Materialized(TableHandle::Owned(output)) = &frame.output else {
        panic!("missing literal output")
    };
    assert_eq!(output.rows_as_words(), [[1], [2], [3], [4]]);
    super::super::release_output(&mut frame, mark);
}

fn check_worker<B, D, P, R, Base, Rows, Union>(
    service: &B,
    frame: &mut Evaluation<'_, D, Store, P, R>,
    rows: &PreparedStep,
) where
    B: OrderedSetsBindingServicePort<
            Outputs: OutputBindingServicePort<
                OutputPolicy = OutputPolicies<ScanRecorder, Base, Rows, Union>,
            >,
        > + ObservationServicePort<Kit = ScanRecorder>,
    P: PlanInputsServicePort<Store>,
    R: FileResourcesServicePort,
{
    let literal = &frame.program.as_ref()[frame.node];
    super::super::check_session(
        &mut B::Session::from((service.set_policy(), frame)),
        literal,
        rows,
    );
    assert_eq!(service.operation_observer().scope, "binding");
    assert_eq!(
        service.outputs().output_policy().observer.scope,
        "publication"
    );
    let bind = "ryo_operators::kernels::concepts::ordered_sets_binding::service::bind_sets";
    let publish = "ryo_operators::operator_catalog::collections::operators::rows::item::run";
    assert_eq!(service.operation_observer().events, Calls(bind, 1));
    assert_eq!(
        service.outputs().output_policy().observer.events,
        Calls(publish, 1)
    );
    assert_eq!(service.operation_observer().events, Calls(publish, 0));
    assert_eq!(
        service.outputs().output_policy().observer.events,
        Calls(bind, 0)
    );
}
