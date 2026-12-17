//! The worker's observer and the selected driver's observer keep separate scopes.
use super::interface::FileRunServicePort as _;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::OperatorName;
use crate::run::interface::RunServicePort as _;
use crate::run::service_test::Calls;
use crate::scalar_bindings::interface::ScalarBindingsServicePort as _;
use crate::test_operations;
use crate::test_tables::Store;
use crate::test_worker;
use crate::worker_frame::interface::WorkerFrameServicePort as _;
use instrumentation::Off;
use instrumentation::recording::Recorder;

#[test]
fn worker_and_driver_recorders_stay_separate() -> Result<(), OperatorFault> {
    let mut work = test_operations::workload(OperatorName::Project, 3, Off)?;
    let outer = Recorder::default();
    let nested = Recorder::default();
    let kernels = test_worker::kernels(crate::kernel_fixture::symbols(Off), Off);
    let functions = kernels.selected_functions().clone();
    let driver = crate::run_driver::factory::new(
        kernels,
        crate::stops::factory::new(
            crate::stops::concepts::decision::factory::new(
                test_worker::evaluation(functions, &Off),
                crate::stops::concepts::sets::factory::new(Off),
                Off,
            ),
            work.worker.prefix().clone(),
            &Off,
        ),
        test_worker::evaluator(Off),
        crate::fact_selection::factory::new(nested.clone(), crate::write_policy::factory::new),
        nested.clone(),
    );
    let mut worker = crate::run::factory::new(
        driver,
        crate::frame_owner::factory::new(
            Store::<false>::default(),
            outer.clone(),
            crate::write_policy::factory::new,
        ),
    );
    // A failed file session must release the frame without replacing either recorder.
    assert_eq!(
        super::factory::new(&mut worker, &mut work.input, &mut work.context)
            .run(&work.plan, u32::MAX.into()),
        Err(OperatorFault::NotRun)
    );
    assert_eq!(outer, Calls("operators.worker.run", 1));
    assert_eq!(nested, Calls("operators.run", 1));
    assert_eq!(nested, Calls("operators.kernel.project", 0));
    assert_eq!(outer, Calls("operators.run", 0));
    assert_eq!(nested, Calls("operators.worker.run", 0));
    assert_eq!(u64::from(worker.counts().step_runs), 0);

    super::factory::new(&mut worker, &mut work.input, &mut work.context)
        .run(&work.plan, work.node)?;
    assert_eq!(outer, Calls("operators.worker.run", 2));
    assert_eq!(outer, Calls("operators.run", 0));
    assert_eq!(outer, Calls("operators.kernel.project", 0));
    assert_eq!(nested, Calls("operators.worker.run", 0));
    assert_eq!(nested, Calls("operators.run", 2));
    assert_eq!(nested, Calls("operators.kernel.project", 1));
    assert_eq!(u64::from(worker.counts().step_runs), 1);
    Ok(())
}
