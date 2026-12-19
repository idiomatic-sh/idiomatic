//! What the `job_scheduling` port asks of the outside: running a number of jobs at once on the workers of the pool the caller runs on.

use ryo_language::Count;

/// Dispatch indexed work on the selected worker pool.
pub(crate) trait JobSchedulingOutboundPort: Send + Sync + AsRef<Self::Policy> {
    /// Policy shared by all scheduling sessions of this worker.
    type Policy: Send + Sync;
    /// A single pass bound to a scheduler for the duration of the run.
    type Job;
    /// A fresh scheduling session with this batch's work.
    type Bound<F: Send + Sync>: for<'a> From<(&'a Self::Policy, F)>
        + JobSchedulingOutboundPort<Job = F>;
    /// Run all items once and return results in input order.
    fn run<T, R>(&self, items: &[T]) -> Vec<R>
    where
        T: Sync,
        R: Send,
        Self::Job: Fn(Count, &T) -> R + Sync;
}
