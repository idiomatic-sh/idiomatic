//! The fake of the `job_scheduling` port: what the provider's tests stand in for it with.

use super::super::interface::JobSchedulingOutboundPort;
use ryo_language::Count;

/// What the provider's tests stand in for `job_scheduling` with: runs items serially on the caller thread.
#[derive(Debug)]
pub(crate) struct JobSchedulingFake<J = ()>(pub(crate) J);

impl<J> AsRef<()> for JobSchedulingFake<J> {
    fn as_ref(&self) -> &() {
        &()
    }
}
impl<F> From<(&(), F)> for JobSchedulingFake<F> {
    fn from(((), job): (&(), F)) -> Self {
        Self(job)
    }
}

impl<J: Send + Sync> JobSchedulingOutboundPort for JobSchedulingFake<J> {
    type Policy = ();
    type Job = J;
    type Bound<F: Send + Sync> = JobSchedulingFake<F>;
    fn run<T, R>(&self, items: &[T]) -> Vec<R>
    where
        T: Sync,
        R: Send,
        J: Fn(Count, &T) -> R + Sync,
    {
        items
            .iter()
            .enumerate()
            .map(|(at, item)| (self.0)(Count::from(at), item))
            .collect()
    }
}

#[cfg(test)]
#[path = "fake_test.rs"]
mod tests;
