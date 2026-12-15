//! Verify frame input resolution supplies relation and producer rows.
use super::service::lent_relation;
use crate::run::interface::Run as _;
use crate::run::types::RunPhase;
use crate::test_operations::workload;
use crate::{NodeTable, OperatorName};
use instrumentation::Off;

#[test]
fn reads_lent_relation_inputs_for_union() {
    let mut work = workload(OperatorName::Union, 3, Off).expect("union workload");
    assert!(
        lent_relation(
            &work.plan,
            work.node,
            &work.worker,
            &RunPhase::File(0.into())
        )
        .is_none()
    );
    let kernels = crate::test_worker::kernels(ryo_symbols::factory::new(Off), Off);
    let driver = crate::RunService::new(
        kernels,
        crate::StopsService::new(
            crate::FunctionItems::all(),
            crate::builder::prefix(Off, &crate::builder::empty_tree()),
            Off,
        ),
        Off,
    );
    driver
        .run(
            &work.plan,
            work.node,
            &mut work.worker,
            &mut work.input,
            &mut work.context,
        )
        .expect("union executes");
    let output = crate::run::service::table(&work.worker, work.node);
    assert!(matches!(output, NodeTable::Materialized(_)));
}

#[test]
fn resolve_input_counts_only_open_readers_and_reports_rejected_acquisitions() {
    use super::interface::InputsServicePort as _;
    use crate::OperatorFault;
    use crate::run::schema::ResolvedInput;

    let kit = instrumentation::recording::Recorder::default();
    let kernels = crate::test_worker::kernels(ryo_symbols::factory::new(Off), kit.clone());
    let mut work = workload(OperatorName::Words, 2, Off).unwrap();
    work.plan.as_mut().nodes.last_mut().unwrap().producers[0] =
        crate::prepare::types::Producer::Supplied(0.into());
    let mut run = crate::kernels::types::Evaluation {
        driver: &work.driver,
        program: &work.plan,
        node: work.node,
        buffers: &mut work.worker,
        inputs: &mut work.input,
        resources: &mut work.context,
        excluded: None,
        frame_slots: &[const { std::cell::OnceCell::new() }; 2],
        primary_reader: None,
        rows_in: 0_u64.into(),
        output: NodeTable::Absent,
    };
    let slot = std::cell::OnceCell::new();
    assert!(matches!(
        kernels.resolve_input(&mut run, u32::MAX.into(), 0.into(), &slot),
        Err(OperatorFault::NotRun)
    ));
    assert!(matches!(
        kernels.resolve_input(&mut run, work.node, 1.into(), &slot),
        Err(OperatorFault::MissingInput)
    ));
    assert!(slot.get().is_none());
    assert!(matches!(
        kernels.resolve_input(&mut run, work.node, 0.into(), &slot),
        Ok(ResolvedInput::Ready(_))
    ));
    assert_eq!(u64::from(run.rows_in), 2);
    assert!(matches!(
        kernels.resolve_input(&mut run, work.node, 0.into(), &slot),
        Err(OperatorFault::WrongBinding)
    ));
    run.inputs.tables.clear();
    let fresh = std::cell::OnceCell::new();
    assert_eq!(
        kernels
            .resolve_input(&mut run, work.node, 0.into(), &fresh)
            .err(),
        Some(OperatorFault::Withheld(0.into()))
    );
    assert!(fresh.get().is_none());
    assert_eq!(u64::from(run.rows_in), 2);
    let snapshot = kit.snapshot().expect("all input attempts closed");
    let points = &snapshot.threads[&std::thread::current().id()].points;
    let measured = &points["ryo_operators::run::concepts::inputs::service::resolve_input"];
    assert_eq!(measured.calls, 5);
    assert_eq!(measured.outcomes["Succeeded"], 1);
    assert_eq!(measured.outcomes["Failed"], 4);
}
