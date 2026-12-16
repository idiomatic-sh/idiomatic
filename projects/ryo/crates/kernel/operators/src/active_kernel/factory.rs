//! Bind a selected operation and its observer for one step.
use super::interface::ActiveKernelServicePort;
use super::service::ActiveKernelService;
use crate::kernel_prepare::types::PreparedStep;
use crate::kernels::types::KernelOutcome;
use instrumentation::Instruments;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

/// The operation retains its own exclusive resources until the step is consumed.
pub fn new<'a, S, I, F>(kit: &'a I, operation: F) -> impl ActiveKernelServicePort<'a, S> + 'a
where
    S: Tables + 'a,
    I: Instruments,
    F: FnOnce(&PreparedStep) -> KernelOutcome<S::Table> + 'a,
{
    ActiveKernelService::new(kit, operation)
}
