//! Pure generic outbound port scheduling LPT work-stealing batches across worker threads.

use super::types::SchedulePlan;

/// Execute scheduled batch items across a configured worker pool with earliest-failure short-circuiting.
pub(crate) trait SchedulerOutboundPort<I>: Send + Sync {
    /// Output produced by each worker thread upon batch completion or panic.
    type Output;

    /// Execute `plan` against shared `input` and return one output per worker thread.
    fn run_batch(&self, plan: SchedulePlan, input: &I) -> Vec<Self::Output>;
}
