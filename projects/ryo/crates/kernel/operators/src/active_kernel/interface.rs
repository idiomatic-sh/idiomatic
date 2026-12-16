//! Select a scoped implementation once, then pass only request data to it.
use crate::kernels::types::{KernelOutcome, KernelRun, PreparedStep};
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

/// Execute one prepared step while borrowing this worker's collaborators.
pub trait ActiveKernelServicePort<'a, S: Tables + 'a> {
    /// Consume the loan and preserve counts and output on either success or refusal.
    fn kernel(self, step: &PreparedStep, run: KernelRun<'a, S>) -> KernelOutcome<S::Table>;
}
