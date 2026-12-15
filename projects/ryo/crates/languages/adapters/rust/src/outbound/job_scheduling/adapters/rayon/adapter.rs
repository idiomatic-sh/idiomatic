//! The job scheduling port, implemented with rayon: the jobs are spread over the workers of the pool the caller runs on, the one the engine
//! installs around the language's work, or rayon's global pool outside one. No pool is built here.

use crate::domain::language::constants::COUNT_JOBS;
use crate::outbound::job_scheduling::interface::JobSchedulingOutboundPort;
use rayon::prelude::*;
use ryo_language::{Count, CountName, Instruments, MeasurementCount, PointName};

/// The rayon job scheduling adapter.
#[derive(Debug)]
pub(super) struct JobSchedulingRayonAdapter<I> {
    /// The kit bound when the provider constructs the scheduler.
    kit: I,
}

impl<I: Instruments> JobSchedulingRayonAdapter<I> {
    /// Bind the caller's measuring kit.
    pub(super) const fn new(kit: I) -> Self {
        Self { kit }
    }
}

impl<I: Instruments> JobSchedulingOutboundPort for JobSchedulingRayonAdapter<I> {
    fn run<T, R>(&self, items: &[T], each: &(impl Fn(Count, &T) -> R + Sync)) -> Vec<R>
    where
        T: Sync,
        R: Send,
    {
        self.kit.measure_with_counts(
            PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(JobSchedulingRayonAdapter.run)
            )),
            &[MeasurementCount {
                name: CountName::from(COUNT_JOBS),
                value: u64::try_from(items.len()).unwrap_or(u64::MAX).into(),
            }],
            || {
                items
                    .par_iter()
                    .enumerate()
                    .map(|(at, item)| each(Count::from(at), item))
                    .collect()
            },
        )
    }
}
