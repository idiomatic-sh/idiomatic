//! A kernel worker binds recipes and constructs the corresponding execution.
use crate::kernel_prepare::interface::KernelPrepareServicePort;
use crate::kernels::concepts::active_kernel::interface::ActiveKernelFactory;
use ryo_table::worker_tables::interface::WorkerTablesServicePort;

/// A complete worker must support both preparation and execution for the same store.
pub trait KernelsServicePort<S: WorkerTablesServicePort>:
    KernelPrepareServicePort + ActiveKernelFactory<S>
{
}
