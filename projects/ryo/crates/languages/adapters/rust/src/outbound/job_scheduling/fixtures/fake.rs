//! The fake of the `job_scheduling` port: what the provider's tests stand in for it with.

use super::super::interface::JobSchedulingOutboundPort;
use ryo_language::Count;

/// What the provider's tests stand in for `job_scheduling` with: runs items serially on the caller thread.
#[derive(Debug)]
pub(crate) struct JobSchedulingFake;

impl JobSchedulingOutboundPort for JobSchedulingFake {
    fn run<T, R>(&self, items: &[T], each: &(impl Fn(Count, &T) -> R + Sync)) -> Vec<R>
    where
        T: Sync,
        R: Send,
    {
        items
            .iter()
            .enumerate()
            .map(|(at, item)| each(Count::from(at), item))
            .collect()
    }
}

#[cfg(test)]
#[path = "fake_test.rs"]
mod tests;
