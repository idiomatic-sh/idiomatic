//! Enter the worker with one exclusive evaluation frame.
use crate::file_resources::interface::FileResourcesServicePort;
use crate::kernels::concepts::worker_policies::interface::WorkerPoliciesServicePort;
use crate::kernels::{
    concepts::kernel_execution::interface::KernelExecutionServicePort, types::Evaluation,
};
use crate::plan_inputs::interface::PlanInputsServicePort;
use crate::run_driver::interface::RunDriverServicePort;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

/// Bind the selected operations and the current frame until the step completes.
pub(crate) trait ExecutionBindingServicePort: WorkerPoliciesServicePort {
    /// Open a resumable invocation of this worker.
    fn execution<'scope, 'r, D, Store, P, R>(
        &'scope self,
        run: &'scope mut Evaluation<'r, D, Store, P, R>,
    ) -> impl KernelExecutionServicePort<'scope, 'r, Store = Store> + 'scope
    where
        Store: Tables + 'r,
        D: RunDriverServicePort<Store>,
        P: PlanInputsServicePort<Store>,
        R: FileResourcesServicePort;
}
