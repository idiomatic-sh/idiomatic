//! Select a scoped implementation once, then pass only request data to it.
use crate::kernel_prepare::types::PreparedStep;
use crate::kernels::types::KernelOutcome;
use instrumentation::Instruments;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

/// Execute one prepared step while borrowing this worker's collaborators.
pub trait ActiveKernelSessionServicePort<'a, S: Tables + 'a> {
    /// Consume the loan and preserve counts and output on either success or refusal.
    fn kernel(self, step: &PreparedStep) -> KernelOutcome<S::Table>;
}

/// Select the activation policy once, then bind it to each exclusive dispatch.
pub trait ActiveKernelServicePort: Clone + Send + Sync {
    /// Recorder selected when this worker was assembled.
    type Kit: Instruments;
    /// Every invocation of this policy borrows the same recorder.
    fn observer(&self) -> &Self::Kit;
    /// Consume one operation with the recorder selected by this worker.
    type Session<'a, S, F>: ActiveKernelSessionServicePort<'a, S> + From<(&'a Self, F)> + 'a
    where
        Self: 'a,
        S: Tables + 'a,
        F: FnOnce(&PreparedStep) -> KernelOutcome<S::Table> + 'a;
}
