//! The `inputs` service's behavior through its contract.

use super::interface::InputsServicePort;
use crate::file_resources::interface::FileResourcesServicePort;
use crate::file_run::{factory as file_run, interface::FileRunServicePort as _};
use crate::kernels::types::Evaluation;
use crate::plan_inputs::interface::PlanInputsServicePort;
use crate::prepare::types::Demand;
use crate::prepare::types::Producer;
use crate::prepare::types_test as prepared;
use crate::relation_fill::interface::RelationFillServicePort as _;
use crate::run::concepts::fact_reader::interface::FactReaderServicePort as _;
use crate::run::concepts::input_reader::interface::InputReaderServicePort as _;
use crate::run::concepts::input_store::interface::InputStoreServicePort;
use crate::run::concepts::inputs::schema::RelationSource;
use crate::run::concepts::inputs::types::{FactSource, ResolvedInput};
use crate::run::interface::RunServicePort as _;
use crate::run::service_test::Recording;
use crate::run::types::FileBuffers;
use crate::run::types::RunPhase;
use crate::run::types::TestFrame;
use crate::scalar_bindings::interface::ScalarBindingsServicePort as _;
use crate::test_dispatch;
use crate::test_tables::{Store, TestTable};
use crate::worker_frame::interface::WorkerFrameServicePort as _;
use crate::{
    operator_catalog::errors::OperatorFault, operator_catalog::types::OperatorName,
    run::types::NodeTable, test_operations,
};
use instrumentation::Off;
use instrumentation::recording::Recorder;
use instrumentation::recording::Snapshot;
use ryo_symbols::intern::types::Dictionary;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use std::cell::OnceCell;

#[test]
fn reads_lent_relation_inputs_for_union() {
    let mut work = test_operations::workload(OperatorName::Union, 3, Off).expect("union workload");
    assert!(matches!(
        RelationSource::from((
            &work.plan,
            work.node,
            &work.worker.frame().scratch,
            &RunPhase::File(0.into())
        )),
        RelationSource::Node
    ));
    let kernels = crate::test_worker::kernels(ryo_symbols::factory::new(Off), Off);
    let functions = kernels.selected_functions().clone();
    let mut driver = crate::run::factory::new(
        crate::run_driver::factory::new(
            kernels,
            crate::stops::factory::new(
                crate::stops::concepts::decision::factory::new(
                    crate::builder::evaluation(functions, &Off),
                    crate::stops::concepts::sets::factory::new(Off),
                    Off,
                ),
                crate::builder::prefix(Off, &work.input.tree),
                &Off,
            ),
            crate::builder::evaluator(Off),
            Off,
        ),
        Store::<false>::default(),
        Off,
    );
    file_run::new(&mut driver, &mut work.input, &mut work.context)
        .run(&work.plan, work.node)
        .expect("union executes");
    let output = driver.table(work.node);
    assert!(matches!(output, NodeTable::Materialized(_)));
}

#[test]
fn resolve_input_counts_only_open_readers_and_reports_rejected_acquisitions() {
    let kit = Recorder::default();
    let inputs = super::factory::new(
        kit.clone(),
        crate::run::concepts::native_tables::factory::new(kit.clone()),
    );
    check(&inputs);
    let snapshot = kit.snapshot().expect("all input attempts closed");
    let points = &snapshot.threads[&std::thread::current().id()].points;
    let measured = &points["ryo_operators::run::concepts::inputs::service::resolve_input"];
    assert_eq!(measured.calls, 5);
    assert_eq!(measured.outcomes["Succeeded"], 1);
    assert_eq!(measured.outcomes["Failed"], 4);
}

fn check<W>(service: &W)
where
    W: InputsServicePort<Kit = Recorder>,
{
    assert_eq!(service.observer(), &Recording(Snapshot::default()));
    let mut work = test_operations::workload(OperatorName::Words, 2, Off).unwrap();
    let shape = test_dispatch::numeric_shape(1);
    work.input.tables[0] = TestTable::from_rows(&shape, &[&[31], &[47]]);
    prepared::edit_graph(&mut work.plan)
        .nodes
        .last_mut()
        .unwrap()
        .producers[0] = Producer::Supplied(0.into());
    let TestFrame { driver, buffers } = work.worker.split_frame();
    let mut run = Evaluation {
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
    let slot = OnceCell::new();
    assert!(matches!(
        W::Reader::from((service, &mut run)).resolve_input(u32::MAX.into(), 0.into(), &slot),
        Err(OperatorFault::NotRun)
    ));
    assert!(matches!(
        W::Reader::from((service, &mut run)).resolve_input(work.node, 1.into(), &slot),
        Err(OperatorFault::MissingInput)
    ));
    assert!(slot.get().is_none());
    let Ok(ResolvedInput::Ready(reader)) =
        W::Reader::from((service, &mut run)).resolve_input(work.node, 0.into(), &slot)
    else {
        panic!("the supplied input should be immediately readable")
    };
    assert_eq!(reader.rows(), 2.into());
    assert_eq!(reader.cell(0.into(), 0.into()), 31.into());
    assert_eq!(reader.cell(1.into(), 0.into()), 47.into());
    assert_eq!(u64::from(run.rows_in), 2);
    assert!(matches!(
        W::Reader::from((service, &mut run)).resolve_input(work.node, 0.into(), &slot),
        Err(OperatorFault::WrongBinding)
    ));
    run.inputs.tables.clear();
    let fresh = OnceCell::new();
    assert_eq!(
        W::Reader::from((service, &mut run))
            .resolve_input(work.node, 0.into(), &fresh)
            .err(),
        Some(OperatorFault::Withheld(0.into()))
    );
    let recording = service
        .observer()
        .snapshot()
        .expect("all reader loans returned");
    let point = &recording.threads[&std::thread::current().id()].points["ryo_operators::run::concepts::inputs::service::resolve_input"];
    assert_eq!(point.calls, 5);
    assert_eq!(point.outcomes["Failed"], 4);
    assert_eq!(slot.get().unwrap().rows_as_words(), [[31], [47]]);
    assert!(fresh.get().is_none());
    assert_eq!(u64::from(run.rows_in), 2);
}

#[test]
fn a_scoped_provider_refusal_does_not_prevent_a_second_fill() {
    let mut work = test_operations::workload(OperatorName::Words, 2, Off).unwrap();
    work.input.fail_next_fill = true;
    let TestFrame { buffers, .. } = work.worker.split_frame();
    check_fill_retry(&mut work.input, buffers, &mut work.context.dictionary);
}

fn check_fill_retry<P>(
    provider: &mut P,
    buffers: &mut FileBuffers<Store>,
    dictionary: &mut Dictionary,
) where
    P: PlanInputsServicePort<Store>,
{
    let relation = 0.into();
    let refused = P::Fill::from((&mut *provider, buffers.writes(), &mut *dictionary));
    assert_eq!(
        refused.fill(relation, &Demand::Exists),
        Err(OperatorFault::Fill(
            String::from("relation provider refused").into()
        ))
    );
    let retry = P::Fill::from((&mut *provider, buffers.writes(), &mut *dictionary));
    assert_eq!(retry.fill(relation, &Demand::Exists), Ok(()));
}

#[test]
fn a_completed_producer_remains_readable_after_replacement_and_cleanup() {
    check_producer(&super::factory::new(
        Off,
        crate::run::concepts::native_tables::factory::new(Off),
    ));
}

fn check_producer<W>(service: &W)
where
    W: InputsServicePort,
{
    let mut work = crate::run::service_test::projections(&[&[7], &[11]]);
    let producer = 0.into();
    let TestFrame { driver, buffers } = work.worker.split_frame();
    let mut run = Evaluation {
        driver,
        program: &work.plan,
        node: work.node,
        buffers,
        inputs: &mut work.input,
        resources: &mut work.context,
        excluded: None,
        frame_slots: &[const { OnceCell::new() }; 2],
        primary_reader: None,
        rows_in: 3_u64.into(),
        output: NodeTable::Absent,
    };
    let slot = OnceCell::new();
    let Ok(ResolvedInput::Node(producer_id)) =
        W::Reader::from((service, &mut run)).resolve_input(work.node, 0.into(), &slot)
    else {
        panic!("the second projection must request the first")
    };
    assert_eq!(producer_id, producer);
    assert_eq!(
        W::Reader::from((service, &mut run))
            .open_node_input(work.node, 0.into(), producer, &slot)
            .err(),
        Some(OperatorFault::NotRun)
    );
    assert!(slot.get().is_none());
    assert_eq!(u64::from(run.rows_in), 3);
    let shape = &work.plan.as_ref().nodes[1].source_shapes[0];
    run.buffers.seed(producer, run.inputs.tables[0].clone());
    let reader = W::Reader::from((service, &mut run))
        .open_node_input(work.node, 0.into(), producer, &slot)
        .unwrap();
    assert_eq!(reader.rows(), 2.into());
    assert_eq!(reader.cell(1.into(), 0.into()), 11.into());
    assert_eq!(u64::from(run.rows_in), 5);
    run.buffers
        .seed(producer, TestTable::from_rows(shape, &[&[23]]));
    assert_eq!(
        W::Reader::from((service, &mut run))
            .open_node_input(work.node, 0.into(), producer, &slot)
            .err(),
        Some(OperatorFault::WrongBinding)
    );
    assert_eq!(u64::from(run.rows_in), 5);
    let fresh = OnceCell::new();
    let replacement = W::Reader::from((service, &mut run))
        .open_node_input(work.node, 0.into(), producer, &fresh)
        .unwrap();
    assert_eq!(u64::from(run.rows_in), 6);
    run.buffers.request_ended();
    assert_eq!(replacement.rows(), 1.into());
    assert_eq!(replacement.cell(0.into(), 0.into()), 23.into());
    assert_eq!(reader.cell(0.into(), 0.into()), 7.into());
}

#[test]
fn a_refused_loan_reuses_the_fill_until_the_file_ends() {
    let mut work = test_operations::workload(OperatorName::Words, 2, Off).unwrap();
    let kit = Recorder::default();
    let shape = test_dispatch::numeric_shape(1);
    work.input.tables[0] = TestTable::from_rows(&shape, &[]);
    let source = FactSource {
        program: &work.plan,
        relation: 0.into(),
        shape: &shape,
    };
    let TestFrame { buffers, .. } = work.worker.split_frame();
    check_pending(&kit, buffers, &mut work.input, &mut work.context, source);
    buffers.ended();
    work.input.tables[0] = TestTable::from_rows(&shape, &[&[53]]);
    let slot = OnceCell::new();
    let fresh = <Store as InputStoreServicePort>::Facts::from((
        &kit,
        &mut *buffers,
        &mut work.input,
        &mut work.context,
    ))
    .read_fact(source, &slot)
    .unwrap();
    assert_eq!(fresh.rows(), 1.into());
    assert_eq!(fresh.cell(0.into(), 0.into()), 53.into());
    assert_eq!(buffers.scratch.empty_fills_mask.0, 0);
    let snapshot = kit.snapshot().unwrap();
    let point = &snapshot.threads[&std::thread::current().id()].points["operators.fill"];
    assert_eq!(point.calls, 2);
    assert_eq!(point.counts["rows_out"], 1);
}

fn check_pending<S>(
    kit: &Recorder,
    buffers: &mut FileBuffers<S>,
    provider: &mut impl PlanInputsServicePort<S>,
    resources: &mut impl FileResourcesServicePort,
    source: FactSource<'_>,
) where
    S: InputStoreServicePort,
{
    let wrong = test_dispatch::numeric_shape(2);
    let refused = OnceCell::new();
    assert_eq!(
        S::Facts::from((kit, &mut *buffers, &mut *provider, &mut *resources))
            .read_fact(
                FactSource {
                    shape: &wrong,
                    ..source
                },
                &refused
            )
            .err(),
        Some(OperatorFault::ShapeMismatch)
    );
    assert_eq!(buffers.scratch.pending_loans, [source.relation]);
    assert_eq!(buffers.scratch.empty_fills_mask.0, 0);
    // First resolve the pending loan, then read from the completed fill.
    let retry = OnceCell::new();
    let cached = OnceCell::new();
    for slot in [&retry, &cached] {
        let reader = S::Facts::from((kit, &mut *buffers, &mut *provider, &mut *resources))
            .read_fact(source, slot)
            .unwrap();
        assert_eq!(reader.rows(), 0.into());
        assert_eq!(reader.width(), 1.into());
        assert_eq!(buffers.scratch.pending_loans.len(), 0);
        assert_eq!(buffers.scratch.empty_fills_mask.0, 1);
    }
    let snapshot = kit.snapshot().unwrap();
    let point = &snapshot.threads[&std::thread::current().id()].points["operators.fill"];
    assert_eq!(point.calls, 1);
    assert_eq!(point.counts["rows_out"], 0);
}
