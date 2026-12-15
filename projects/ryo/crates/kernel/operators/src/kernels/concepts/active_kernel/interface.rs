//! Select a scoped implementation once, then pass only request data to it.
use crate::file_resources::interface::FileResourcesServicePort;
use crate::kernels::types::{KernelOutcome, KernelRun, PreparedStep};
use crate::plan_inputs::interface::PlanInputsServicePort;
use crate::run::concepts::run_driver::interface::RunDriverServicePort;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

/// Select the active execution for a particular kernel worker.
pub trait ActiveKernelFactory<S: Tables> {
    /// Inject the recursive producer driver, providers and file-local resources.
    fn bind<'a, D, P, R>(
        kernels: &'a Self,
        driver: &'a D,
        inputs: &'a mut P,
        resources: &'a mut R,
    ) -> impl ActiveKernelServicePort<'a, S> + 'a
    where
        S: 'a,
        D: RunDriverServicePort<S>,
        P: PlanInputsServicePort<S>,
        R: FileResourcesServicePort;
}

/// Execute one prepared step while borrowing this worker's collaborators.
pub trait ActiveKernelServicePort<'a, S: Tables + 'a> {
    /// Consume the loan and preserve counts and output on either success or refusal.
    fn kernel(self, step: &PreparedStep, run: KernelRun<'a, S>) -> KernelOutcome<S::Table>;
}
