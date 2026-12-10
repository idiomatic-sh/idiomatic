//! The job scheduling port, implemented with rayon: the jobs are spread over the workers of the pool the caller runs on, the one the engine
//! installs around the language's work, or rayon's global pool outside one. No pool is built here.

use crate::outbound::job_scheduling::interface::JobSchedulingPort;
use rayon::prelude::*;
use ryo_language::Count;

/// The rayon job scheduling adapter.
#[derive(Debug)]
pub(crate) struct JobSchedulingRayonAdapter;

impl JobSchedulingPort for JobSchedulingRayonAdapter {
    fn run<T, R>(&self, items: &[T], each: &(impl Fn(Count, &T) -> R + Sync)) -> Vec<R>
    where
        T: Sync,
        R: Send,
    {
        items
            .par_iter()
            .enumerate()
            .map(|(at, item)| each(Count::from(at), item))
            .collect()
    }
}
