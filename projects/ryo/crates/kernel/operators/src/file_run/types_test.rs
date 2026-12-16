//! The selected driver and outer observer retain their own scopes on a borrowed file.
use super::types::FileLoan;
use crate::file_run::interface::FileRunServicePort as _;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::OperatorName;
use crate::run::interface::RunServicePort;
use crate::test_operations;
use crate::test_tables::Store;
use crate::test_worker::Work;
use crate::worker_frame::interface::WorkerFrameServicePort as _;
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_symbols::intern::interface::InternServicePort;
use ryo_tree::tree_read::interface::TreeReadServicePort;

#[test]
fn loan_retains_the_worker_recorder_and_driver_session() -> Result<(), OperatorFault> {
    let mut work = test_operations::workload(OperatorName::Project, 3, Off)?;
    let recorder = Recorder::default();
    check_loan(&mut work, &recorder)?;
    assert_eq!(u64::from(work.worker.counts().step_runs), 1);
    Ok(())
}

fn check_loan<Tree, Words, W>(
    work: &mut Work<Tree, Words, W>,
    recorder: &Recorder,
) -> Result<(), OperatorFault>
where
    Tree: TreeReadServicePort,
    Words: InternServicePort,
    W: RunServicePort<Store>,
{
    let chosen = W::File::from((&mut work.worker, &mut work.input, &mut work.context)).into();
    let mut loan = FileLoan::from((recorder, chosen.demand));
    assert!(std::ptr::eq(loan.observer, recorder));
    loan.demand.run(&work.plan, work.node)?;
    Ok(())
}
