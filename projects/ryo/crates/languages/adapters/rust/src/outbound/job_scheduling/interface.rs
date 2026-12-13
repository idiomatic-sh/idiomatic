//! What the `job_scheduling` port asks of the outside: running a number of jobs at once on the workers of the pool the caller runs on.

use ryo_language::Count;

/// What every `job_scheduling` adapter implements.
pub(crate) trait JobSchedulingOutboundPort: Send + Sync {
    /// Applies `each` to every indexed element of `items` on the caller's worker pool, returning
    /// answers in item order without starting a new pool.
    fn run<T, R>(&self, items: &[T], each: &(impl Fn(Count, &T) -> R + Sync)) -> Vec<R>
    where
        T: Sync,
        R: Send;
}
