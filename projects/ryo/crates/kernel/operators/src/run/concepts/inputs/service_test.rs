//! The `inputs` service's behavior through its contract.

use super::interface::InputsServicePort;
use crate::file_run::{factory as file_run, interface::FileRunServicePort as _};
use crate::kernels::types::Evaluation;
use crate::plan_inputs::interface::PlanInputsServicePort;
use crate::prepare::types::Demand;
use crate::prepare::types::Producer;
use crate::prepare::types_test as prepared;
use crate::relation_fill::interface::RelationFillServicePort as _;
use crate::run::concepts::input_reader::interface::InputReaderServicePort as _;
use crate::run::concepts::inputs::schema::RelationSource;
use crate::run::concepts::inputs::types::ResolvedInput;
use crate::run::interface::RunServicePort as _;
use crate::run::service_test::Recording;
use crate::run::types::FileBuffers;
use crate::run::types::RunPhase;
use crate::run::types::TestFrame;
use crate::scalar_bindings::interface::ScalarBindingsServicePort as _;
use crate::test_tables::Store;
use crate::worker_frame::interface::WorkerFrameServicePort as _;
use crate::{
    operator_catalog::errors::OperatorFault, operator_catalog::types::OperatorName,
    run::types::NodeTable, test_operations,
};
use instrumentation::Off;
use instrumentation::recording::Recorder;
use instrumentation::recording::Snapshot;
use ryo_symbols::intern::types::Dictionary;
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
    assert!(matches!(
        W::Reader::from((service, &mut run)).resolve_input(work.node, 0.into(), &slot),
        Ok(ResolvedInput::Ready(_))
    ));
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
