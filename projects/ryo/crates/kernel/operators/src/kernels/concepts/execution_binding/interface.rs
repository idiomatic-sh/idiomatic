//! Enter the worker with one exclusive evaluation frame.
use crate::file_resources::interface::FileResourcesServicePort;
use crate::kernels::concepts::axis_binding::interface::AxisBindingServicePort;
use crate::kernels::concepts::unary_binding::interface::UnaryBindingServicePort;
use crate::kernels::{
    concepts::kernel_execution::interface::KernelExecutionServicePort, types::Evaluation,
};
use crate::plan_inputs::interface::PlanInputsServicePort;
use crate::run::concepts::writers::interface::WritersServicePort;
use crate::run_driver::interface::RunDriverServicePort;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

/// Bind the selected operations and the current frame until the step completes.
pub(crate) trait ExecutionBindingServicePort {
    /// The output policy selected for this worker.
    type Writers: WritersServicePort;
    /// Borrow the output policy across store loans.
    fn writers(&self) -> &Self::Writers;
    /// The caller-selected hierarchy policy.
    type Hierarchy: AxisBindingServicePort;
    /// Borrow the same policy for input planning and traversal.
    fn hierarchy(&self) -> &Self::Hierarchy;
    /// The caller-selected single-input worker.
    type Unary: UnaryBindingServicePort;
    /// Borrow the unary worker for this invocation.
    fn unary(&self) -> &Self::Unary;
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
