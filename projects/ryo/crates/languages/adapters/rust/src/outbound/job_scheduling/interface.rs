//! What the `job_scheduling` port asks of the outside: running a number of jobs at once on the workers of the pool the caller runs on.

use super::types::JobResults;
use ryo_language::Count;

/// Dispatch indexed work on the selected worker pool.
pub(crate) trait JobSchedulingOutboundPort<Job = ()>:
    Send + Sync + AsRef<Self::Policy>
{
    /// Policy shared by all scheduling sessions of this worker.
    type Policy: Send + Sync;
    /// A fresh scheduling session with this batch's work.
    type Bound<F: Send + Sync>: for<'a> From<(&'a Self::Policy, F)> + JobSchedulingOutboundPort<F>;
    /// Run all items once and return results in input order.
    fn run<T, R>(&self, items: &[T]) -> JobResults<R>
    where
        T: Sync,
        R: Send,
        Job: Fn(Count, &T) -> R + Sync;
}
