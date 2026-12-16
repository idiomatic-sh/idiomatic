//! A kernel worker binds recipes and constructs the corresponding execution.
use crate::active_kernel::interface::ActiveKernelServicePort;
use crate::file_resources::interface::FileResourcesServicePort;
use crate::kernel_prepare::interface::KernelPrepareServicePort;
use crate::plan_inputs::interface::PlanInputsServicePort;
use crate::run_driver::interface::RunDriverServicePort;
use ryo_table::worker_tables::interface::WorkerTablesServicePort;

/// A complete worker must support both preparation and execution for the same store.
pub trait KernelsServicePort<S: WorkerTablesServicePort>: KernelPrepareServicePort {
    /// Scalar vocabulary selected for this worker.
    type Selection;
    /// Bind the worker's execution policy to one exclusive set of file resources.
    type Active<'a, D, P, R>: ActiveKernelServicePort<'a, S>
        + From<(&'a Self, &'a D, &'a mut P, &'a mut R)>
        + 'a
    where
        Self: 'a,
        S: 'a,
        D: RunDriverServicePort<S> + 'a,
        P: PlanInputsServicePort<S> + 'a,
        R: FileResourcesServicePort + 'a;
}
