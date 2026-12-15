//! A kernel worker binds recipes and constructs the corresponding execution.
use crate::active_kernel::interface::ActiveKernelFactory;
use crate::kernel_prepare::interface::KernelPrepareServicePort;
use ryo_table::worker_tables::interface::WorkerTablesServicePort;

/// A complete worker must support both preparation and execution for the same store.
pub trait KernelsServicePort<S: WorkerTablesServicePort>:
    KernelPrepareServicePort + ActiveKernelFactory<S>
{
    /// Scalar vocabulary selected for this worker.
    type Selection;
}
